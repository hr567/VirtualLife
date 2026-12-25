// Read-only Visual Studio disassembly evidence for the original gas minigame audio.
// This research command never starts N2Game.exe or changes original assets.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = 'research/original/N2Game.exe';
const target = resolve(root, 'tests/fixtures/original-gas-audio.json');
const explicit = process.argv.find(arg => arg.startsWith('--dumpbin='))?.slice(10);
let dumpbin = explicit ?? process.env.DUMPBIN;
const locator = 'C:/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe';
if (!dumpbin && existsSync(locator)) {
  const found = spawnSync(locator, ['-latest', '-products', '*', '-requires',
    'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-find',
    'VC\\Tools\\MSVC\\**\\bin\\Hostx64\\x86\\dumpbin.exe'], { encoding: 'utf8' });
  if (found.error || found.status !== 0) throw found.error ?? new Error(found.stderr);
  dumpbin = found.stdout.trim().split(/\r?\n/).find(Boolean);
}
if (!dumpbin) throw new Error('Microsoft Visual Studio dumpbin is required');
const binary = readFileSync(resolve(root, source));
const result = spawnSync(dumpbin, ['/nologo', '/disasm', resolve(root, source)], {
  encoding: 'utf8', maxBuffer: 32 * 1024 * 1024,
});
if (result.error || result.status !== 0) throw result.error ?? new Error(result.stderr);
const pe = binary.readUInt32LE(0x3c), optional = pe + 24;
const imageBase = binary.readUInt32LE(optional + 28);
const sectionStart = optional + binary.readUInt16LE(pe + 20);
const sections = Array.from({ length: binary.readUInt16LE(pe + 6) }, (_, index) => {
  const at = sectionStart + index * 40;
  return { virtual: binary.readUInt32LE(at + 12), size: binary.readUInt32LE(at + 16), raw: binary.readUInt32LE(at + 20) };
});
function bytesAt(address, length) {
  const rva = address - imageBase;
  const section = sections.find(section => rva >= section.virtual && rva + length <= section.virtual + section.size);
  if (!section) throw new Error(`No original bytes at ${address.toString(16)}`);
  return binary.subarray(section.raw + rva - section.virtual, section.raw + rva - section.virtual + length);
}
const instructions = [];
for (const line of result.stdout.split(/\r?\n/)) {
  const match = /^\s*([0-9A-F]{8}):\s+((?:[0-9A-F]{2}\s+)+)(\S.*)$/.exec(line);
  if (match) instructions.push({ address: parseInt(match[1], 16), bytes: match[2].trim().replace(/\s+/g, ''), instruction: match[3].trim().replace(/\s+/g, ' ') });
  else if (/^\s+(?:[0-9A-F]{2}\s*)+$/.test(line) && instructions.length) instructions.at(-1).bytes += line.trim().replace(/\s+/g, '');
}
if (instructions.length < 10000) throw new Error('Unexpected Visual Studio disassembly');
const hex = address => address.toString(16).toUpperCase().padStart(8, '0');
function row(instruction) {
  if (!instruction) throw new Error('Original instruction missing');
  const expected = Buffer.from(instruction.bytes, 'hex');
  if (!bytesAt(instruction.address, expected.length).equals(expected)) throw new Error(`Original bytes differ at ${hex(instruction.address)}`);
  return { address: hex(instruction.address), bytes: instruction.bytes.toLowerCase(), instruction: instruction.instruction };
}
const span = (start, end) => instructions.filter(row => row.address >= start && row.address < end).map(row);
const evidence = {
  formatVersion: 1,
  source: { path: source, bytes: binary.length, sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; PE bytes checked; no original program execution',
  construction: span(0x425680, 0x426150),
  sounds: [[0x4b68b4,0x47a6ec],[0x4b6854,0x47a6f0],[0x4b690c,0x47a6cc],[0x4b68ac,0x47a6d0],[0x4b6880,0x47a6d4],[0x4b6888,0x47a6d8],[0x4b6870,0x47a6e0],[0x4b6848,0x47a6dc],[0x4b68dc,0x47a6e4],[0x4b68c8,0x47a6e8]].map(([object, pointer]) => {
    const address = bytesAt(pointer, 4).readUInt32LE(), bytes = bytesAt(address, 40);
    return { object: hex(object), pointer: hex(pointer), address: hex(address), name: bytes.subarray(0, bytes.indexOf(0)).toString('ascii') };
  }),
  main: span(0x4265a0, 0x42744f),
  release: span(0x426150, 0x4264b0),
  help: span(0x4264b0, 0x4265a0),
  play: span(0x45a370, 0x45a3e0),
  stop: span(0x45a3e0, 0x45a413),
  seek: span(0x45a420, 0x45a435),
  status: span(0x45a440, 0x45a479),
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original gas audio evidence differs');
} else writeFileSync(target, content);
console.log(JSON.stringify({ source: evidence.source.sha256, sounds: evidence.sounds, spans: Object.fromEntries(Object.entries(evidence).filter(([, v]) => Array.isArray(v) && v[0]?.instruction).map(([k,v]) => [k, v.length])) }));
