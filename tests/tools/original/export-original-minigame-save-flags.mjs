// Source-derived lifecycle evidence; this never launches the original game.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = 'research/original/N2Game.exe';
const target = resolve(root, 'tests/fixtures/original-minigame-save-flags.json');
let dumpbin = process.argv.find(arg => arg.startsWith('--dumpbin='))?.slice(10) ?? process.env.DUMPBIN;
const locator = 'C:/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe';
if (!dumpbin && existsSync(locator)) {
  const result = spawnSync(locator, ['-latest', '-products', '*', '-requires',
    'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-find',
    'VC\\Tools\\MSVC\\**\\bin\\Hostx64\\x86\\dumpbin.exe'], { encoding: 'utf8' });
  if (result.error || result.status !== 0) throw result.error ?? new Error(result.stderr);
  dumpbin = result.stdout.trim().split(/\r?\n/).find(Boolean);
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
const instructions = [];
for (const line of result.stdout.split(/\r?\n/)) {
  const match = /^\s*([0-9A-F]{8}):\s+((?:[0-9A-F]{2}\s+)+)(\S.*)$/.exec(line);
  if (match) instructions.push({ address: parseInt(match[1], 16), bytes: match[2].trim().replace(/\s+/g, ''), instruction: match[3].trim().replace(/\s+/g, ' ') });
  else if (/^\s+(?:[0-9A-F]{2}\s*)+$/.test(line) && instructions.length) instructions.at(-1).bytes += line.trim().replace(/\s+/g, '');
}
const hex = address => address.toString(16).toUpperCase().padStart(8, '0');
function checked(row) {
  if (!row) throw new Error('Missing original instruction');
  const rva = row.address - imageBase, expected = Buffer.from(row.bytes, 'hex');
  const section = sections.find(item => rva >= item.virtual && rva + expected.length <= item.virtual + item.size);
  if (!section || !binary.subarray(section.raw + rva - section.virtual, section.raw + rva - section.virtual + expected.length).equals(expected)) {
    throw new Error(`Original PE bytes differ at ${hex(row.address)}`);
  }
  return { address: hex(row.address), bytes: row.bytes.toLowerCase(), instruction: row.instruction };
}
const span = (start, end) => instructions.filter(row => row.address >= start && row.address < end).map(checked);
function expect(address, instruction) {
  const row = checked(instructions.find(row => row.address === address));
  if (row.instruction !== instruction) throw new Error(`Unexpected original instruction at ${row.address}: ${row.instruction}`);
  return row;
}
expect(0x414699, 'mov esi,1');
expect(0x4146a9, 'mov dword ptr ds:[0047AD54h],esi');
expect(0x4146af, 'mov dword ptr ds:[0047AD58h],esi');
expect(0x414900, 'call 00414690');
expect(0x41b1f6, 'mov ebp,1');
expect(0x41b25c, 'mov dword ptr ds:[0047AD54h],ebp');
expect(0x41b262, 'mov dword ptr ds:[0047AD58h],ebp');
expect(0x4265c1, 'xor ebp,ebp');
expect(0x426667, 'call 004264B0');
expect(0x426672, 'mov dword ptr ds:[0047AD54h],ebp');
expect(0x42937f, 'xor ebp,ebp');
expect(0x4293f6, 'call 00429240');
expect(0x42940d, 'mov dword ptr ds:[0047AD58h],ebp');

const evidence = {
  formatVersion: 1,
  source: { path: source, bytes: binary.length, sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; every retained instruction checked against PE bytes. Cases are statically derived from unconditional stores after instruction-dialog return, not observed GUI runs.',
  fieldOrder: ['gas', 'tracking'],
  fields: [
    { game: 'gas', variant: 0, global: '0047AD54', nativeOffset: 0x1dcc, write: '00426672', help: '004264B0' },
    { game: 'tracking', variant: 1, global: '0047AD58', nativeOffset: 0x1dd0, write: '0042940D', help: '00429240' },
  ],
  cases: [
    { name: 'new-life', flags: [1, 1] },
    { name: 'gas-ready-before-dismissal', flags: [1, 1] },
    { name: 'gas-ready-after-dismissal', flags: [0, 1] },
    { name: 'gas-ready-after-12000ms-timeout', flags: [0, 1] },
    { name: 'tracking-ready-before-dismissal', flags: [1, 1] },
    { name: 'tracking-ready-after-12000ms-without-dismissal', flags: [1, 1] },
    { name: 'tracking-ready-after-dismissal', flags: [1, 0] },
    { name: 'both-intros-dismissed', flags: [0, 0] },
    { name: 'reincarnation', flags: [1, 1] },
  ],
  initialization: span(0x414690, 0x4146b5),
  newLifeCalls: span(0x4148f1, 0x414905),
  reincarnation: span(0x41b1e5, 0x41b268),
  gasEntry: span(0x4265a0, 0x42668e),
  gasHelp: span(0x4264b0, 0x42659d),
  trackingEntry: span(0x429350, 0x429426),
  trackingHelp: span(0x429240, 0x429344),
  originalSave: span(0x40ed40, 0x40f32c),
  originalLoadGas: span(0x40fdf9, 0x40fe05),
  originalLoadTracking: span(0x40fd40, 0x40fd57),
  allGlobalReferences: instructions.filter(row => /0047AD5[48]h/.test(row.instruction)).map(checked),
  limits: 'These flags have no gameplay reads in this executable; this records native save state fidelity only. Escape and Enter dismiss both dialogs. Gas also returns on timeout; tracking timeout writes its separate round-exit flag but does not return from its dialog.',
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original minigame save flag evidence differs');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), cases: evidence.cases.length, references: evidence.allGlobalReferences.length, sourceSha256: evidence.source.sha256 }));
