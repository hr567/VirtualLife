// Read-only Visual Studio disassembly evidence for the six original minigames.
// This research command never starts N2Game.exe or changes original assets.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = 'research/original/N2Game.exe';
const target = resolve(root, 'tests/fixtures/original-minigame-input.json');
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
const callSites = (start, end, targets) => instructions
  .filter(row => row.address >= start && row.address < end && targets.includes(row.instruction))
  .map(instruction => ({ ...row(instruction), context: span(instruction.address - 28, instruction.address + 12) }));
function help(start, end) {
  const code = span(start, end), scanCodes = [], keyEvents = [];
  for (let index = 0; index < code.length; index++) {
    if (!/^call 00459B(?:60|A0)$/.test(code[index].instruction)) continue;
    const pushed = code.slice(Math.max(0, index - 3), index).reverse().find(row => /^push [0-9A-F]+h?$/.test(row.instruction));
    if (!pushed) throw new Error(`Missing help scan code at ${code[index].address}`);
    const value = parseInt(pushed.instruction.slice(5).replace(/h$/, ''), 16);
    if (!scanCodes.includes(value)) scanCodes.push(value);
    const edge = code[index].instruction.endsWith('A0') ? 'up' : 'down';
    if (!keyEvents.some(event => event.scanCode === value && event.edge === edge)) keyEvents.push({ scanCode: value, edge });
  }
  return { scanCodes, keyEvents, leftMouseHeld: code.some(row => /\[eax\+14h\]/.test(row.instruction)), rightMouse: code.some(row => /\[eax\+1Ch\]/.test(row.instruction)), code };
}
const evidence = {
  formatVersion: 1,
  source: { path: source, bytes: binary.length, sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; every recorded instruction checked against the original PE bytes; no original GUI execution',
  help: {
    fire: help(0x451510, 0x45155c), hammer: help(0x4569d0, 0x456a1c),
    fist: help(0x40e1f0, 0x40e2dc), gas: help(0x4264b0, 0x4265a0),
    firebee: help(0x445700, 0x4458a0), tracking: help(0x429240, 0x429350),
  },
  rewardCounterInput: span(0x453b5f, 0x453c15),
  fireCallsTheSameCounter: span(0x450ee3, 0x450f06),
  rewardSubmission: {
    // The strict >1500ms return bypasses every bonus draw. Each caller still
    // submits its own final surface; these spans are static PE evidence only.
    counterReturn: span(0x453c54, 0x453c6c),
    counterDraw: span(0x453cce, 0x453d25),
    fistCapture: span(0x40dd4f, 0x40dd67),
    fist: span(0x40de7b, 0x40dee3),
    gas: span(0x42550e, 0x425572),
    tracking: span(0x4291be, 0x429222),
    firebee: span(0x445d6d, 0x445dd1),
    fire: span(0x450edd, 0x4513d7),
    hammer: span(0x45669c, 0x4567ed),
  },
  originalKeyQueries: span(0x459b60, 0x459bd0),
  gasPlayInput: callSites(0x4265a0, 0x427400, ['call 00459BA0']),
  trackingMemorizeInput: callSites(0x428810, 0x428a80, ['call 004599E0', 'call 004599A0', 'call 00429240']),
  trackingRoundDriver: span(0x4293c9, 0x4294c0),
  trackingConstruction: span(0x427550, 0x427cd0),
  trackingRoundFeedback: span(0x428a80, 0x429140),
  trackingSummary: span(0x4294bd, 0x429657),
  trackingLossShake: span(0x44c8c0, 0x44ca04),
  trackingSoundCalls: callSites(0x427f50, 0x429140, ['call 0045A370', 'call 0045A3E0', 'call 0045A440']),
  trackingShuffleWait: span(0x4282a0, 0x428420),
  trackingCursor: span(0x428f50, 0x429140),
  originalAnimationClock: span(0x4585c0, 0x458610),
  trackingLossFall: {
    step: bytesAt(0x46b270, 8).readDoubleLE(),
    limit: bytesAt(0x46b278, 8).readDoubleLE(),
  },
  hammerTargetHit: span(0x4547a0, 0x454910),
  hammerTargetSpawn: span(0x454910, 0x4549a0),
  hammerTargetSounds: span(0x455700, 0x455f20),
  hammerSoundNames: [0x46c06c, 0x46c084, 0x46c09c, 0x46c0cc].map(address => {
    const bytes = bytesAt(address, 24);
    return { address: hex(address), value: bytes.subarray(0, bytes.indexOf(0)).toString('ascii') };
  }),
  gasSoundConstruction: span(0x425680, 0x425730),
  gasMusicCalls: callSites(0x4264b0, 0x427450, ['call 0045A370', 'call 0045A3E0', 'call 004264B0']),
  firebeeMusicAndReward: callSites(0x445df0, 0x446e00, ['call 0045A370', 'call 0045A3E0', 'call 00445CF0', 'call 00445BC0']),
  firebeeSubmission: {
    // Score is read before collision settlement. Even a terminating boss hit
    // continues drawing; the loop tests finished only after the final Flip.
    scoreBeforeHits: span(0x445ffc, 0x446022),
    bossHitScore: span(0x446958, 0x446973),
    bossHitFinished: span(0x446a12, 0x446a37),
    terminalDrawAndSubmit: span(0x446ad7, 0x446c5b),
    rewardAndExit: span(0x446c5b, 0x446d01),
    releaseSoundBuffers: span(0x445bc0, 0x445be9),
  },
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original minigame input evidence differs');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), sourceSha256: evidence.source.sha256,
  helpInputs: Object.fromEntries(Object.entries(evidence.help).map(([key, value]) => [key, { scanCodes: value.scanCodes, rightMouse: value.rightMouse }])) }));
