// Static Visual Studio evidence for the final encounter's last submission,
// palette programs, cursor and teardown. Never execute the original target.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = resolve(root, 'research/original/N2Game.exe');
const target = resolve(root, 'tests/fixtures/original-final-ending.json');
const binary = readFileSync(source);
const sha256 = createHash('sha256').update(binary).digest('hex');
if (sha256 !== 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0') {
  throw new Error('Original final-battle PE identity changed');
}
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
  else if (/^\s+(?:[0-9A-F]{2}\s*)+$/.test(line) && instructions.length) {
    instructions.at(-1).bytes += line.trim().replace(/\s+/g, '').toLowerCase();
  }
}
function span(from, to) {
  const rows = instructions.filter(row => parseInt(row.address, 16) >= from && parseInt(row.address, 16) < to);
  if (!rows.length || parseInt(rows[0].address, 16) !== from) throw new Error(`Missing span ${from.toString(16)}`);
  let cursor = from;
  for (const row of rows) {
    const address = parseInt(row.address, 16), rva = address - imageBase, bytes = Buffer.from(row.bytes, 'hex');
    const section = sections.find(section => rva >= section.virtual && rva + bytes.length <= section.virtual + section.size);
    if (address !== cursor || !section || !binary.subarray(section.raw + rva - section.virtual,
      section.raw + rva - section.virtual + bytes.length).equals(bytes)) throw new Error(`Original bytes differ at ${row.address}`);
    cursor += bytes.length;
  }
  return rows;
}
const evidence = {
  formatVersion: 1,
  source: { path: 'research/original/N2Game.exe', sha256 },
  method: 'Microsoft Visual Studio dumpbin /disasm with contiguous PE-byte comparison; no original target execution or GUI',
  constructorPalette: span(0x443b40, 0x443d15),
  constructionPaletteRestore: span(0x443ee1, 0x443f1b),
  combatPaletteAndInput: span(0x444548, 0x4446d6),
  stationaryHandHoverAndClick: span(0x443260, 0x443880),
  healthIndexZero: span(0x442380, 0x4425da),
  terminalAndCleanup: span(0x445201, 0x4453e5),
  flip: span(0x456c20, 0x456c50),
  paletteFromBmp: span(0x456cd0, 0x456d30),
  paletteSection: span(0x456dd0, 0x456e30),
  paletteGetSet: span(0x456eb0, 0x456ef0),
  // Both helpers update entries 1..255 exactly 83 times. Only Toward waits:
  // SetEntries first, then GetTickCount busy-wait >= the argument (10ms).
  darkenPalette: span(0x457050, 0x4570f4),
  towardPalette: span(0x457100, 0x457259),
  flcPaletteConversion: span(0x457c30, 0x457d00),
  flcConstructorPalette: span(0x458300, 0x4584f0),
  gdiTextWrappers: span(0x458c50, 0x458d70),
  indexedFill: span(0x458e40, 0x458f90),
  indexedFillFallback: span(0x458d70, 0x458da0),
  cursorConstruction: span(0x459590, 0x459680),
  cursorBlit: span(0x4596e0, 0x4597a0),
  inputSampling: span(0x4597a0, 0x4599e0),
  heldPointer: span(0x4599e0, 0x459a20),
  destruction: span(0x441350, 0x441850),
  releaseSound: span(0x45a310, 0x45a370),
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original final-ending evidence changed');
} else writeFileSync(target, content);
const records = Object.values(evidence).filter(Array.isArray).flat();
console.log(JSON.stringify({ checked: process.argv.includes('--check'), sourceSha256: sha256,
  instructions: records.length, bytes: records.reduce((sum, row) => sum + row.bytes.length / 2, 0), fixture: target }));
