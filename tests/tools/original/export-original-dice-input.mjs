// Recover map dice visibility and input directly from the original executable.
// Visual Studio disassembly is checked against the PE; the game is never run.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = resolve(root, 'research/original/N2Game.exe');
const target = resolve(root, 'tests/fixtures/original-dice-input.json');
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
const evidence = {
  formatVersion: 1,
  source: { path: 'research/original/N2Game.exe', sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; every instruction checked against original PE bytes; no original process execution',
  // 4b657c=attached spirit, 4b64d6=spirit id, 4b64ac=travel flag,
  // 49b89c=cheat selector. The eight buttons have no open/closed menu state.
  drawChoicesConditionAndLoop: span(0x408cfd, 0x408d52),
  // A released choice sets action 9 and selected value 1..8. Cannon release
  // or Enter down sets the same action with value 0 (random). The full
  // dispatcher contains no Space or number-key handlers for dice.
  idleMapInput: span(0x414ee0, 0x41509c),
  mouseRelease: span(0x459a20, 0x459a90),
  keyPress: span(0x459b60, 0x459ba0),
  buttonPointerState: span(0x45a090, 0x45a2c0),
  // Native hover/held use strict interiors. Release uses closed rectangles,
  // including the shared edge of neighbouring 51-pixel dice buttons.
  hover: span(0x4599b0, 0x4599e0),
  held: span(0x4599e0, 0x459a20),
  closedContains: span(0x45aae0, 0x45ab10),
  buttonGeometry: span(0x407ed0, 0x407f9b),
  // The map is drawn and flipped before the dispatcher scans released buttons.
  // On a shared edge both button sprites use row2, then the lower value wins.
  drawBeforeDispatch: span(0x414f90, 0x414f97),
  drawHud: span(0x410296, 0x41029b),
  presentMap: span(0x4102ff, 0x410321),
  surfaceFlip: span(0x456c20, 0x456c4d),
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original map dice input evidence changed');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), instructions: Object.values(evidence).filter(Array.isArray).reduce((sum, rows) => sum + rows.length, 0), sourceSha256: evidence.source.sha256, fixture: target }));
