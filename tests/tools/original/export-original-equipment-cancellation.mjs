// Recover equipment cancellation/results and their input with Visual Studio.
// This reads the executable and disassembles it; it never starts the game.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = resolve(root, 'research/original/N2Game.exe');
const target = resolve(root, 'tests/fixtures/original-equipment-cancellation.json');
let dumpbin = process.env.DUMPBIN;
if (!dumpbin) {
  const found = spawnSync('C:/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe',
    ['-latest', '-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64',
      '-find', 'VC\\Tools\\MSVC\\**\\bin\\Hostx64\\x86\\dumpbin.exe'], { encoding: 'utf8' });
  if (found.error || found.status !== 0) throw found.error ?? new Error(found.stderr);
  dumpbin = found.stdout.trim().split(/\r?\n/).find(Boolean);
}
if (!dumpbin) throw new Error('Visual Studio dumpbin is required');
const result = spawnSync(dumpbin, ['/nologo', '/disasm', source], { encoding: 'utf8', maxBuffer: 32 * 1024 * 1024 });
if (result.error || result.status !== 0) throw result.error ?? new Error(result.stderr);
const binary = readFileSync(source);
const pe = binary.readUInt32LE(0x3c), optional = pe + 24, imageBase = binary.readUInt32LE(optional + 28);
const start = optional + binary.readUInt16LE(pe + 20);
const sections = Array.from({ length: binary.readUInt16LE(pe + 6) }, (_, index) => {
  const at = start + index * 40;
  return { virtual: binary.readUInt32LE(at + 12), size: binary.readUInt32LE(at + 16), raw: binary.readUInt32LE(at + 20) };
});
const instructions = [];
for (const line of result.stdout.split(/\r?\n/)) {
  const match = /^\s*([0-9A-F]{8}):\s+((?:[0-9A-F]{2}\s+)+)(\S.*)$/.exec(line);
  if (match) instructions.push({ address: match[1], bytes: match[2].trim().replace(/\s+/g, '').toLowerCase(), instruction: match[3].trim().replace(/\s+/g, ' ') });
  else if (/^\s+(?:[0-9A-F]{2}\s*)+$/.test(line) && instructions.length) instructions.at(-1).bytes += line.trim().replace(/\s+/g, '').toLowerCase();
}
function span(from, to) {
  const selected = instructions.filter(row => parseInt(row.address, 16) >= from && parseInt(row.address, 16) < to);
  if (!selected.length) throw new Error(`No original instructions at ${from.toString(16)}`);
  return selected.map(row => {
    const rva = parseInt(row.address, 16) - imageBase, bytes = Buffer.from(row.bytes, 'hex');
    const section = sections.find(section => rva >= section.virtual && rva + bytes.length <= section.virtual + section.size);
    if (!section || !binary.subarray(section.raw + rva - section.virtual, section.raw + rva - section.virtual + bytes.length).equals(bytes)) throw new Error(`Source bytes differ at ${row.address}`);
    return row;
  });
}
function at(address) { return span(address, address + 1)[0]; }
function bytesAt(address, length) {
  const rva = address - imageBase;
  const section = sections.find(section => rva >= section.virtual && rva + length <= section.virtual + section.size);
  if (!section) throw new Error(`No original data at ${address.toString(16)}`);
  return binary.subarray(section.raw + rva - section.virtual, section.raw + rva - section.virtual + length);
}
const pointer = bytesAt(0x493c7c, 4).readUInt32LE();
const message = bytesAt(pointer, 512);
const farewell = new TextDecoder('gbk').decode(message.subarray(0, message.indexOf(0)));
const waitMs = Buffer.from(at(0x43d7bc).bytes, 'hex').readUInt32LE(2);
if (waitMs !== Buffer.from(at(0x43dafe).bytes, 'hex').readUInt32LE(2)) throw new Error('Original cancellation waits differ');
const evidence = {
  formatVersion: 1,
  source: { path: 'research/original/N2Game.exe', bytes: binary.length, sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; each instruction verified against original PE bytes; no original process execution',
  farewell: { pointerAddress: '00493C7C', textAddress: pointer.toString(16).toUpperCase().padStart(8, '0'),
    text: farewell, waitMs, purchasePhase: 3, researchPhase: 2 },
  purchase: [0x43da2c, 0x43da32, 0x43da35, 0x43da37, 0x43da3d, 0x43da42, 0x43da55,
    0x43da5c, 0x43d7bc, 0x43d7c2, 0x43d7c4, 0x43d7ca].map(at),
  research: [0x43dd3a, 0x43dd3f, 0x43dd42, 0x43dd44, 0x43dd46, 0x43dd4b, 0x43dd5e,
    0x43dd6b, 0x43dafe, 0x43db04, 0x43db06, 0x43db08, 0x43db24, 0x43db35, 0x43db3e].map(at),
  enterExitsCurrentMode: span(0x43d78e, 0x43d7a7),
  purchaseResultFullScreenRelease: span(0x43d902, 0x43d931),
  researchResultFullScreenRelease: span(0x43da91, 0x43db46),
  modeChoiceEscapePress: span(0x43d438, 0x43d44b),
  purchaseResearchEscapeRelease: span(0x43de0e, 0x43de27),
  statShopEscapeRelease: span(0x42cd8e, 0x42cda2),
  itemShopEscapeRelease: span(0x43bdab, 0x43bdc6),
  inputHelpers: [...span(0x459a20, 0x459a8a), ...span(0x459b60, 0x459be4)],
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original equipment input evidence changed');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), instructions: Object.values(evidence).filter(Array.isArray).reduce((sum, rows) => sum + rows.length, 0), sourceSha256: evidence.source.sha256, fixture: target }));
