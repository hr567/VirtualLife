// Recover housing input and interrupted reward settlement with Visual Studio.
// This reads the executable and disassembles it; it never starts the game.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = resolve(root, 'research/original/N2Game.exe');
const target = resolve(root, 'tests/fixtures/original-housing-input.json');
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
function wordAt(address) {
  const rva = address - imageBase;
  const section = sections.find(section => rva >= section.virtual && rva + 2 <= section.virtual + section.size);
  if (!section) throw new Error(`No original word at ${address.toString(16)}`);
  return binary.readInt16LE(section.raw + rva - section.virtual);
}
const americanCharmBonus = wordAt(0x47adfe);
if (americanCharmBonus !== 150) throw new Error('Original American house charm bonus changed');
const evidence = {
  formatVersion: 1,
  source: { path: 'research/original/N2Game.exe', sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; each instruction verified against original PE bytes; no original process execution',
  housingBackRelease: span(0x42ae89, 0x42ae9f),
  browseLeftRelease: span(0x42b133, 0x42b16d),
  browseRightRelease: span(0x42b1b4, 0x42b1ed),
  fourSequentialRewardCalls: span(0x42afd4, 0x42b05b),
  rewardDigits: span(0x42b3b4, 0x42b43b),
  addOnlyAfterDigitLands: span(0x42b6e5, 0x42b78b),
  escapeExitsOnlyCurrentReward: span(0x42b898, 0x42b8cd),
  // Complete calls establish that reward animation never polls a mouse button.
  rewardFunctionCalls: span(0x42b2e0, 0x42b930).filter(row => row.instruction.startsWith('call ')),
  example: {
    method: 'Static derivation from the original reward table and instructions, not an observed game run',
    houseStyle: 1, house: 'American', bonusAddress: '0047ADFE', attribute: 'charm',
    startingValue: 100, bonus: americanCharmBonus, completedValue: 100 + americanCharmBonus,
    escapeBeforeFirstDigitValue: 100, escapeAfterHundredsDigitValue: 200,
    followingAttributesStillRun: ['morality', 'intelligence', 'stamina'],
  },
  inputHelpers: [...span(0x459b60, 0x459be4)],
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original housing input evidence changed');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), instructions: Object.values(evidence).filter(Array.isArray).reduce((sum, rows) => sum + rows.length, 0), sourceSha256: evidence.source.sha256, fixture: target }));
