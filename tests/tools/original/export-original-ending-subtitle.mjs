// Recover ending subtitle alignment and end-image input with Visual Studio.
// This reads and disassembles the original executable without starting it.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = resolve(root, 'research/original/N2Game.exe');
const target = resolve(root, 'tests/fixtures/original-ending-subtitle.json');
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
if (binary.readUInt16LE(optional) !== 0x10b) throw new Error('Expected original PE32 executable');
const start = optional + binary.readUInt16LE(pe + 20);
const sections = Array.from({ length: binary.readUInt16LE(pe + 6) }, (_, index) => {
  const at = start + index * 40;
  return { virtual: binary.readUInt32LE(at + 12), size: binary.readUInt32LE(at + 16), raw: binary.readUInt32LE(at + 20) };
});
function fileOffset(address, length = 1) {
  const rva = address - imageBase;
  const section = sections.find(section => rva >= section.virtual && rva + length <= section.virtual + section.size);
  if (!section) throw new Error(`Unmapped original address ${address.toString(16)}`);
  return section.raw + rva - section.virtual;
}
function stringAt(address) {
  const offset = fileOffset(address), end = binary.indexOf(0, offset);
  if (end < 0) throw new Error(`Unterminated import name at ${address.toString(16)}`);
  return binary.toString('ascii', offset, end);
}
function importedAt(address) {
  let descriptor = fileOffset(imageBase + binary.readUInt32LE(optional + 104), 20);
  for (; binary.readUInt32LE(descriptor + 12); descriptor += 20) {
    const originalThunk = binary.readUInt32LE(descriptor), firstThunk = binary.readUInt32LE(descriptor + 16);
    const index = (address - imageBase - firstThunk) / 4;
    if (index < 0 || !Number.isInteger(index)) continue;
    const thunk = imageBase + (originalThunk || firstThunk);
    for (let i = 0; ; i++) {
      const value = binary.readUInt32LE(fileOffset(thunk + i * 4, 4));
      if (!value) break;
      if (i === index) {
        if (value & 0x80000000) throw new Error('Expected a named import');
        return { dll: stringAt(imageBase + binary.readUInt32LE(descriptor + 12)), name: stringAt(imageBase + value + 2) };
      }
    }
  }
  throw new Error(`Missing original import ${address.toString(16)}`);
}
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
    const bytes = Buffer.from(row.bytes, 'hex'), offset = fileOffset(parseInt(row.address, 16), bytes.length);
    if (!binary.subarray(offset, offset + bytes.length).equals(bytes)) throw new Error(`Source bytes differ at ${row.address}`);
    return row;
  });
}
const subtitleDraw = span(0x45259c, 0x4525c3);
const flagsInstruction = subtitleDraw.find(row => row.address === '004525A6');
const callInstruction = subtitleDraw.find(row => row.address === '004525BD');
const drawTextImport = importedAt(0x46b1b4);
if (flagsInstruction?.bytes !== '6a01' || callInstruction?.bytes !== 'ff15b4b14600'
  || drawTextImport.name !== 'DrawTextA' || drawTextImport.dll.toUpperCase() !== 'USER32.DLL') throw new Error('Original subtitle DrawTextA contract changed');
const subtitleRect = Array.from({ length: 4 }, (_, index) => binary.readInt32LE(fileOffset(0x46b958 + index * 4, 4)));
const evidence = {
  formatVersion: 1,
  source: { path: 'research/original/N2Game.exe', sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; each instruction verified against original PE bytes; import names and RECT read from PE; no original process execution',
  subtitle: { rectAddress: '0046B958', rect: subtitleRect, flags: 1, flagsName: 'DT_CENTER', importAddress: '0046B1B4', imported: drawTextImport },
  subtitleRectangleSetup: span(0x4524cd, 0x452526),
  subtitleDraw,
  endImageInput: span(0x452d45, 0x452d97),
  mouseButtonState: span(0x45988a, 0x4598b8),
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original ending presentation evidence changed');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), sourceSha256: evidence.source.sha256, fixture: target }));
