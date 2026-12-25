// Static evidence from the unmodified EXE, using Visual Studio's disassembler.
// This command never launches the original game. It is a research check, not a
// dependency of the distributable game or its normal build.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = 'research/original/N2Game.exe';
const target = resolve(root, 'tests/fixtures/original-map-lifecycle.json');
const explicit = process.argv.find(arg => arg.startsWith('--dumpbin='))?.slice(10);
const locator = 'C:/Program Files (x86)/Microsoft Visual Studio/Installer/vswhere.exe';
let dumpbin = explicit ?? process.env.DUMPBIN;
if (!dumpbin && existsSync(locator)) {
  const found = spawnSync(locator, ['-latest', '-products', '*', '-requires',
    'Microsoft.VisualStudio.Component.VC.Tools.x86.x64', '-find',
    'VC\\Tools\\MSVC\\**\\bin\\Hostx64\\x86\\dumpbin.exe'], { encoding: 'utf8' });
  if (found.error) throw found.error;
  if (found.status !== 0) throw new Error(found.stderr || 'Visual Studio installation lookup failed');
  dumpbin = found.stdout?.trim().split(/\r?\n/).find(Boolean);
}
if (!dumpbin) throw new Error('Visual Studio dumpbin is required; provide --dumpbin=PATH');
const binary = readFileSync(resolve(root, source));
const result = spawnSync(dumpbin, ['/nologo', '/disasm', resolve(root, source)], {
  encoding: 'utf8', maxBuffer: 32 * 1024 * 1024,
});
if (result.error || result.status !== 0) throw result.error ?? new Error(result.stderr);

// Resolve addresses using the EXE's real PE sections, and verify that every
// selected instruction is backed by the original bytes at that address.
const pe = binary.readUInt32LE(0x3c), optional = pe + 24;
const imageBase = binary.readUInt32LE(optional + 28);
const count = binary.readUInt16LE(pe + 6), sectionStart = optional + binary.readUInt16LE(pe + 20);
const sections = Array.from({ length: count }, (_, index) => {
  const at = sectionStart + index * 40;
  return { virtual: binary.readUInt32LE(at + 12), size: binary.readUInt32LE(at + 16), raw: binary.readUInt32LE(at + 20) };
});
function bytesAt(address, length) {
  const rva = address - imageBase;
  const section = sections.find(section => rva >= section.virtual && rva + length <= section.virtual + section.size);
  if (!section) throw new Error(`No source bytes at ${address.toString(16)}`);
  return binary.subarray(section.raw + rva - section.virtual, section.raw + rva - section.virtual + length);
}
const instructions = [];
for (const line of result.stdout.split(/\r?\n/)) {
  const match = /^\s*([0-9A-F]{8}):\s+((?:[0-9A-F]{2}\s+)+)(\S.*)$/.exec(line);
  if (match) instructions.push({ address: Number.parseInt(match[1], 16), bytes: match[2].trim().split(/\s+/).join(''), instruction: match[3].trim().replace(/\s+/g, ' ') });
  else if (/^\s+(?:[0-9A-F]{2}\s*)+$/.test(line) && instructions.length) instructions.at(-1).bytes += line.trim().replace(/\s+/g, '');
}
if (instructions.length < 10000) throw new Error('Unexpected Visual Studio disassembly output');
const hex = value => value.toString(16).toUpperCase().padStart(8, '0');
function row(instruction) {
  if (!instruction) throw new Error('Expected original instruction is missing');
  const expected = Buffer.from(instruction.bytes, 'hex');
  if (!bytesAt(instruction.address, expected.length).equals(expected)) throw new Error(`Instruction bytes differ at ${hex(instruction.address)}`);
  return { address: hex(instruction.address), bytes: instruction.bytes.toLowerCase(), instruction: instruction.instruction };
}
const at = address => row(instructions.find(instruction => instruction.address === address));
const calls = target => instructions.filter(instruction => instruction.instruction === `call ${hex(target)}`).map(row);
const span = (start, end) => instructions.filter(instruction => instruction.address >= start && instruction.address < end).map(row);
const selected = addresses => addresses.map(at);
const evidence = {
  formatVersion: 1,
  source: { path: source, bytes: binary.length, sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; static original instructions, no original process execution',
  lightEnterCalls: calls(0x419fa0),
  lightLeaveCalls: calls(0x41a230),
  turnSettlementOrder: [
    ['missionSettlement', 0x415d10], ['spiritDeparture', 0x415d4c],
    ['firstMissionPaper', 0x415d98], ['missionPaperFold', 0x415da0],
    ['levelUp', 0x415e47], ['levelDownFlag', 0x415e54],
    ['levelDown', 0x415e5d], ['clearLevelDownFlag', 0x415e65],
    ['careerTransformation', 0x415e73],
  ].map(([event, address]) => ({ event, ...at(address) })),
  missionPenaltySetsDeferredFlag: at(0x40be8b),
  nativeLoadMusic: {
    travel: selected([0x40f677, 0x40f6ae, 0x40f6ef]),
    mainMap: selected([0x40fa4d, 0x40fa84, 0x40fac5]),
    afterRestore: selected([0x40ff03, 0x40ff5e]),
  },
  mapReloadMusic: selected([0x419ed0, 0x419f0a, 0x419f4c]),
  idleMapInput: {
    // Entire map input dispatcher: mouse buttons, Enter, F, then secret codes.
    // The complete direct call sets establish that camera steps only occur in
    // 00414BE0, the character walking routine, never from map arrow keys.
    dispatch: span(0x414ee0, 0x41509c),
    horizontalCameraStepCalls: calls(0x45b350),
    verticalCameraStepCalls: calls(0x45b3d0),
    cameraRepositionCalls: calls(0x45b450),
  },
  inventoryNameColours: {
    selectedPaletteIndices: [0x404f0a, 0x4062a0, 0x406fb1].map(address => {
      const instruction = at(address);
      if (instruction.bytes !== '6a01') throw new Error('Native selected-name palette index changed');
      return bytesAt(address, 2)[1];
    }),
    ordinarySelectedName: span(0x404f07, 0x404f15),
    specialSelectedName: span(0x40629d, 0x4062ab),
    equipmentSelectedName: span(0x406fae, 0x406fbc),
    equipmentUnselectedName: span(0x40701f, 0x4070ab),
  },
  volumeSlider: {
    // The raw thumb X is retained; percentage is only derived for the mixer.
    // Both hit rectangles poll the current held state, with strict Y edges.
    setPercentage: span(0x45a660, 0x45a691),
    getPercentage: span(0x45a6a0, 0x45a6d0),
    updateHeldPixel: span(0x45a6d0, 0x45a750),
    heldInterior: span(0x4599e0, 0x459a13),
  },
  overviewTiming: {
    initialize: span(0x402870, 0x402890),
    markerInitialize: span(0x402ba0, 0x402c07),
    drawLoop: span(0x402ce9, 0x402da4),
    markerStep: span(0x4585c0, 0x458610),
  },
  overviewPalette: {
    hudRange: span(0x4083be, 0x408408),
    terrainRange: span(0x417c6d, 0x417c87),
    entryOrder: selected([0x414aaa, 0x414aaf, 0x40ff03, 0x40ff08,
      0x4161a1, 0x416a53, 0x419cbe, 0x419e90, 0x4157fa]),
    // The complete call list shows that overview does not replace the active
    // global palette after the HUD has installed its original 222..254 range.
    overviewCalls: span(0x402800, 0x402e70).filter(row => row.instruction.startsWith('call ')),
    hudPointer: {
      address: hex(0x47367c), bytes: bytesAt(0x47367c, 4).toString('hex'),
      target: hex(bytesAt(0x47367c, 4).readUInt32LE(0)),
      text: bytesAt(bytesAt(0x47367c, 4).readUInt32LE(0), 64).toString('ascii').split('\0')[0],
    },
  },
  panelInput: {
    // Complete call lists of the panel loops; none invokes a keyboard reader.
    // Their shared Back control only checks mouse release/hover.
    panelCalls: [
      ['status', 0x401550, 0x402800], ['ordinary', 0x404630, 0x405c60],
      ['special', 0x405c60, 0x406a30], ['equipment', 0x406a30, 0x407fa0],
      ['skills', 0x41cd20, 0x41d8a0], ['careerHistory', 0x41d8a0, 0x41e050],
    ].map(([panel, start, end]) => ({ panel, start: hex(start), end: hex(end),
      calls: span(start, end).filter(row => row.instruction.startsWith('call ')) })),
    backButtonUpdate: span(0x459d80, 0x459e60),
    confirmation: span(0x4251e0, 0x425270),
    relationshipDoubleClick: span(0x438ee5, 0x438ef3),
    relationshipMainContinue: span(0x43878e, 0x4387c5),
    relationshipNoticeContinue: span(0x438a73, 0x438b00),
    relationshipEscape: [0x438921, 0x4392b9, 0x4395fa, 0x439954].map(at),
    skillsHeldScroll: span(0x41d76c, 0x41d7ce),
    careerHistoryHeldScroll: span(0x41de9f, 0x41df15),
  },
  animatedButton: {
    constructBoth: selected([0x459cb8, 0x459cce, 0x459cf5, 0x459d0b]),
    updateBothBeforeHitTest: selected([0x459d8f, 0x459d92, 0x459d97, 0x459d9a]),
    housing: selected([0x429906, 0x429d19, 0x429e1e, 0x459c0e, 0x42aa5a, 0x42aa7e, 0x42ae84]),
    allocation: selected([0x42090c, 0x4209dd, 0x420aee, 0x420c41]),
  },
  finalCardFrames: {
    createFiveIndependentPairs: selected([
      0x441198, 0x4411fa, 0x44120e, 0x441214,
      0x441269, 0x4412cb, 0x4412df, 0x4412e5,
      0x441308, 0x44130b, 0x44130e,
    ]),
    updateSelectedOnly: selected([0x4435ca, 0x4435d0, 0x4435d8, 0x4435ed]),
    updateHoveredOnly: selected([0x443651, 0x443658, 0x443665, 0x44367a]),
    strictIntervalAndSingleStep: span(0x4585c0, 0x45860c),
  },
  soundMethods: {
    play: span(0x45a370, 0x45a3e0),
    stop: span(0x45a3e0, 0x45a420),
    resetCursor: span(0x45a420, 0x45a440),
  },
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original map lifecycle evidence differs; inspect the original instructions before updating');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), sourceSha256: evidence.source.sha256,
  instructions: instructions.length, lightEnterCalls: evidence.lightEnterCalls.map(call => call.address),
  lightLeaveCalls: evidence.lightLeaveCalls.map(call => call.address), fixture: target }));
