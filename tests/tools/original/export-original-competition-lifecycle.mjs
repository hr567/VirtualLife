// Record original quiz input, commentary and award submission boundaries with the
// Visual Studio disassembler. This does not execute or launch the old game.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = resolve(root, 'research/original/N2Game.exe');
const target = resolve(root, 'tests/fixtures/original-competition-lifecycle.json');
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
  return instructions.filter(row => parseInt(row.address, 16) >= from && parseInt(row.address, 16) < to).map(row => {
    const rva = parseInt(row.address, 16) - imageBase, bytes = Buffer.from(row.bytes, 'hex');
    const section = sections.find(section => rva >= section.virtual && rva + bytes.length <= section.virtual + section.size);
    if (!section || !binary.subarray(section.raw + rva - section.virtual, section.raw + rva - section.virtual + bytes.length).equals(bytes)) throw new Error(`Source bytes differ at ${row.address}`);
    return row;
  });
}
const evidence = {
  formatVersion: 1,
  source: { path: 'research/original/N2Game.exe', sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; static original instructions, no original process execution',
  mouseAndKeyboard: span(0x44af2c, 0x44b128),
  resetSelectionAfterAnswer: span(0x44b17c, 0x44b1c9),
  delayedCommentary: span(0x44b768, 0x44b7a2),
  milestoneCommentary: span(0x44b876, 0x44b8e9),
  inputHelpers: [...span(0x459a20, 0x459a8a), ...span(0x459b00, 0x459be4)],
  animationClock: {
    constructorEpochAndFirstFrame: span(0x4583f7, 0x458415),
    globalTickAndSingleStep: span(0x4585c0, 0x45860c),
    explicitFramePreservesClock: span(0x4585a0, 0x4585b9),
  },
  awardSubmission: {
    // Reaching the final FLC frame sets an exit flag; both loops still draw
    // and Flip that frame before testing the flag. The money award settles
    // after rank's final Flip, and palette fade/cleanup follow money's Flip.
    rank: span(0x44c52f, 0x44c5c6),
    prizeSettlement: span(0x44c5c6, 0x44c603),
    moneyPalette: span(0x44c6df, 0x44c731),
    money: span(0x44c731, 0x44c7c6),
    afterMoney: span(0x44c7c6, 0x44c87f),
    releaseSoundBuffers: span(0x447b66, 0x447bf4),
    releaseAwardAnimations: span(0x447cf6, 0x447d49),
    // The argument is read, but this helper has no Sleep/GetTickCount wait.
    // Preserve the actual instructions rather than inventing a fade duration.
    darkenPalette: span(0x457050, 0x4570f4),
  },
  soundBuffers: {
    ordinaryCard: span(0x432a3d, 0x432a49),
    finalCard: span(0x4437e1, 0x4437ee),
    runningLaunch: span(0x449ebb, 0x449ede),
    runningLoopedResult: span(0x449dd1, 0x449dde),
    play: span(0x45a370, 0x45a3e0),
    stop: span(0x45a3e0, 0x45a413),
    rewind: span(0x45a420, 0x45a440),
  },
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original quiz lifecycle evidence changed');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), instructions: instructions.length, sourceSha256: evidence.source.sha256, fixture: target }));
