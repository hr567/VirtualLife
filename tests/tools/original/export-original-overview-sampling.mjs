// Static original-EXE parameters plus an independent modern Windows offscreen
// DirectDraw observation. Re-observe with the adjacent PowerShell entrypoint;
// node ... --check validates the saved observation without running DirectDraw.
import { createHash } from 'node:crypto';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';
import os from 'node:os';

const root = resolve(import.meta.dirname, '../../..');
const target = resolve(root, 'tests/fixtures/original-overview-sampling.json');
const sourcePath = 'research/original/N2Game.exe';
const binary = readFileSync(resolve(root, sourcePath));
const digest = value => createHash('sha256').update(value).digest('hex');
const source = { path: sourcePath, bytes: binary.length, sha256: digest(binary) };
if (source.sha256 !== 'e725c9c7dd9de766cd1bf66dba18260858e447980c65efbd292a9cd3687ef4c0') throw new Error('Original EXE identity changed');
const argument = name => process.argv.find(arg => arg.startsWith(`--${name}=`))?.slice(name.length + 3);
const parseJson = path => JSON.parse(readFileSync(path, 'utf8').replace(/^\uFEFF/, ''));
const pe = binary.readUInt32LE(0x3c), optional = pe + 24, base = binary.readUInt32LE(optional + 28);
const sectionStart = optional + binary.readUInt16LE(pe + 20);
const sections = Array.from({ length: binary.readUInt16LE(pe + 6) }, (_, i) => {
  const at = sectionStart + i * 40;
  return { va: base + binary.readUInt32LE(at + 12), size: binary.readUInt32LE(at + 16), raw: binary.readUInt32LE(at + 20) };
});
const hex = value => value.toString(16).padStart(8, '0');
function bytesAt(address, count) {
  const section = sections.find(s => address >= s.va && address + count <= s.va + s.size);
  if (!section) throw new Error(`Unmapped original bytes: ${hex(address)}`);
  return binary.subarray(section.raw + address - section.va, section.raw + address - section.va + count);
}
function stringAt(address) { return bytesAt(address, 160).toString('latin1').split('\0')[0]; }
function pointerTable(address, count) {
  return Array.from({ length: count }, (_, index) => {
    const at = address + index * 4, bytes = bytesAt(at, 4), pointer = bytes.readUInt32LE();
    return { index, address: hex(at), bytes: bytes.toString('hex'), pointer: hex(pointer), string: stringAt(pointer) };
  });
}
function verified(row) {
  if (!row) throw new Error('Missing original instruction');
  const address = typeof row.address === 'number' ? row.address : Number.parseInt(row.address, 16);
  if (!bytesAt(address, row.bytes.length / 2).equals(Buffer.from(row.bytes, 'hex'))) throw new Error(`Instruction differs at ${hex(address)}`);
  return { ...row, address: hex(address) };
}
const rangeDefinitions = [
  ['overview', 0x402800, 0x402e70], ['bmpConstructor', 0x458830, 0x458860],
  ['bmpInitializer', 0x4589c0, 0x458ad0], ['loadBitmapSurface', 0x45cf40, 0x45d0b2],
  ['copyBitmapWithGdi', 0x45d150, 0x45d259], ['stretchSurfaceWithDirectDraw', 0x458f30, 0x458f8a],
  ['readBitmapPalette', 0x45d260, 0x45d44b], ['installHudAndFacePalette', 0x4083be, 0x408408],
  ['installFirstActorPalette', 0x401207, 0x401223], ['installTerrainPalette', 0x417c6d, 0x417c87],
];
const selectedAddresses = [0x4143c5, 0x4143cf, 0x4143d9, 0x4143e3, 0x414a15, 0x414aaa, 0x414aaf,
  0x40ff03, 0x40ff08, 0x416190, 0x4161a1, 0x4161bf, 0x416a42, 0x416a53, 0x416a68,
  0x419a50, 0x419a55, 0x419a5b, 0x419ab0, 0x419cbe, 0x419e90, 0x419eae,
  0x4090a2, 0x4090a7, 0x4090b1, 0x414f92, 0x410336, 0x4157fa];
function originalEvidence(dumpPath, saved) {
  let ranges, selectedInstructions;
  if (dumpPath) {
    const rows = [];
    for (const line of readFileSync(dumpPath, 'utf8').split(/\r?\n/)) {
      const match = /^\s*([0-9A-F]{8}):\s+((?:[0-9A-F]{2}\s+)+)(.*)$/.exec(line);
      if (match) rows.push({ address: Number.parseInt(match[1], 16), bytes: match[2].replace(/\s+/g, '').toLowerCase(), instruction: match[3].replace(/\s+/g, ' ').trim() });
      else if (/^\s+(?:[0-9A-F]{2}\s*)+$/.test(line) && rows.length) rows.at(-1).bytes += line.trim().replace(/\s+/g, '').toLowerCase();
    }
    ranges = rangeDefinitions.map(([name, start, end]) => {
      const instructions = rows.filter(row => row.address >= start && row.address < end).map(verified);
      return { name, start: hex(start), endExclusive: hex(end), instructionCount: instructions.length,
        byteCount: instructions.reduce((n, row) => n + row.bytes.length / 2, 0), instructions };
    });
    selectedInstructions = selectedAddresses.map(address => verified(rows.find(row => row.address === address)));
  } else {
    if (!saved) throw new Error('Supply --dump=VS_DISASSEMBLY when creating evidence');
    ranges = saved.ranges.map((range, index) => {
      const [name, start, end] = rangeDefinitions[index] ?? [];
      if (range.name !== name || range.start !== hex(start) || range.endExclusive !== hex(end)) throw new Error('Original instruction range changed');
      if (range.instructionCount !== range.instructions.length || range.byteCount !== range.instructions.reduce((n, row) => n + row.bytes.length / 2, 0)) throw new Error('Original range byte counts changed');
      return { ...range, instructions: range.instructions.map(verified) };
    });
    selectedInstructions = saved.selectedInstructions.map(verified);
    if (selectedInstructions.map(row => row.address).join() !== selectedAddresses.map(hex).join()) throw new Error('Original selected instructions changed');
  }
  const total = { instructions: ranges.reduce((n, row) => n + row.instructions.length, 0), bytes: ranges.reduce((n, range) => n + range.instructions.reduce((m, row) => m + row.bytes.length / 2, 0), 0) };
  if (total.instructions !== 1067 || total.bytes !== 3312) throw new Error('Audited original byte span changed');
  return {
    method: 'Visual Studio dumpbin /disasm; all selected instructions checked against original PE bytes; original EXE is never executed.',
    total, ranges, selectedInstructions,
    tables: { actorDirectories: pointerTable(0x477448, 62), actorAnimationSuffixes: pointerTable(0x472060, 12), faceBitmaps: pointerTable(0x477350, 62), hud: pointerTable(0x47367c, 1) },
    surfaceGuid: { address: '0046c1a8', bytes: bytesAt(0x46c1a8, 16).toString('hex'), name: 'IID_IDirectDrawSurface3' },
    overviewStretchVtable: { address: '0046d938', bytes: bytesAt(0x46d938, 4).toString('hex'), target: hex(bytesAt(0x46d938, 4).readUInt32LE()) },
    parameters: { bitmapMode: 2, surfaceCaps: 0x840, surfaceCapsNames: ['DDSCAPS_OFFSCREENPLAIN', 'DDSCAPS_SYSTEMMEMORY'], paletteCaps: 0x44,
      gdiFileFlags: 0x2010, gdiRop: 0x00cc0020, gdiSourceRect: [0, 0, 640, 480], gdiDestinationRect: [0, 0, 640, 480],
      directDrawSourceRect: [0, 0, 640, 480], directDrawDestinationSurface: [640, 480], directDrawFlags: 0x01000000,
      directDrawEffects: null, directDrawColorKey: false, destinationTileSize: 'trunc(640/columns), trunc(480/rows)',
      exclusiveRightAndBottom: true, threeColumnRightMargin: 1 },
    palette: { base: 'install/bmp/empty.bmp', sections: [
      { first: 2, last: 161, source: 'current map .m00' },
      { first: 162, last: 201, source: 'canonical actor w1a frame0, original decoded FLC RGB &252' },
      { first: 202, last: 221, source: 'current face BMP' },
      { first: 222, last: 254, source: 'install/bmp/pm06a010.bmp' },
    ], reserved: [[0, 0, 0, 0], [1, 255, 0, 127], [255, 255, 255, 255]],
    actorIndex: 'sex*31 + stage + (profession == -1 ? 0 : profession)',
    cycleSnapshot: 'Map cycle update at 00410336 precedes overview; 00402800 does not update it. Current maps only acient155..161.',
    entryOrders: { newAndLoad: ['empty/loading', 'terrain', 'actor', 'light202..254', 'HUD222..254', 'face202..221'],
      reentryAndTravel: ['empty/loading', 'terrain', 'HUD222..254', 'face202..221', 'actor'], careerTransformation: ['temporary222..254', 'new actor after35frames', 'new HUD/face afteranimation'] } },
  };
}
const formulas = {
  floor: (i, source, destination) => Math.floor(i * source / destination),
  centerFloor: (i, source, destination) => Math.floor((i + .5) * source / destination),
  endpointRound: (i, source, destination) => Math.round(i * (source - 1) / (destination - 1)),
  ...Object.fromEntries([8, 12, 16, 20, 24, 28].map(bits => [`truncatedFixed${bits}`, (i, source, destination) => {
    const step = Math.floor(source * 2 ** bits / destination);
    return Math.floor((Math.floor(step / 2) + i * step) / 2 ** bits);
  }])),
};
function comparisons(cases) {
  return cases.map(row => ({ destination: row.destination, destinationOrigin: row.destinationOrigin,
    formulas: Object.fromEntries(Object.entries(formulas).map(([name, formula]) => {
      const mismatchExamples = []; let mismatchCount = 0;
      for (const [axis, indices, sourceSize, destinationSize] of [['x', row.sourceX, 640, row.destination[0]], ['y', row.sourceY, 480, row.destination[1]]]) {
        indices.forEach((actual, index) => {
          const expected = formula(index, sourceSize, destinationSize);
          if (actual !== expected) { mismatchCount++; if (mismatchExamples.length < 8) mismatchExamples.push({ axis, index, actual, formula: expected }); }
        });
      }
      return [name, { mismatchCount, mismatchExamples }];
    })),
    parkPixel593_293: { sampled: row.sourceX.includes(593) && row.sourceY.includes(293), destinationX: row.sourceX.indexOf(593), destinationY: row.sourceY.indexOf(293) },
  }));
}
function validateCases(cases) {
  const expected = [[213, 160, 0, 0], [213, 160, 426, 320], [160, 120, 0, 0], [160, 120, 480, 360], [128, 96, 0, 0], [128, 96, 512, 384], [160, 96, 0, 0], [160, 96, 480, 384]];
  if (cases.length !== expected.length) throw new Error('Incomplete original-size observation');
  cases.forEach((row, index) => {
    if ([...row.destination, ...row.destinationOrigin].join() !== expected[index].join() || row.source.join() !== '640,480') throw new Error('Observed rectangles changed');
    if (row.sourceX.length !== row.destination[0] || row.sourceY.length !== row.destination[1] || row.separabilityErrors || row.outsideNonzero) throw new Error('Incomplete raw-index sampling observation');
    if (row.sourceX.some(x => !Number.isInteger(x) || x < 0 || x >= 640) || row.sourceY.some(y => !Number.isInteger(y) || y < 0 || y >= 480)) throw new Error('Invalid source index');
    if (index % 2 && (row.sourceX.join() !== cases[index - 1].sourceX.join() || row.sourceY.join() !== cases[index - 1].sourceY.join())) throw new Error('Observed sampling depends on destination origin');
  });
}
const observedPath = argument('observe');
const saved = observedPath && !process.argv.includes('--check') ? undefined : parseJson(target);
const original = originalEvidence(argument('dump'), saved?.original);
let cases, observation;
if (observedPath) {
  const rows = readFileSync(observedPath, 'utf8').replace(/^\uFEFF/, '').trim().split(/\r?\n/).map(line => JSON.parse(line));
  const results = rows.filter(row => row.type === 'hresult');
  if (results.length !== 230 || results.some(row => row.hex !== '0x00000000' || row.signed !== 0)) throw new Error('DirectDraw observation failed; inspect raw HRESULTs');
  cases = rows.filter(row => row.type === 'sampling').map(({ type, ...row }) => row);
  const dllPath = resolve(process.env.SystemRoot ?? 'C:/Windows', 'System32/ddraw.dll');
  observation = { method: rows.find(row => row.type === 'method'), platform: { release: os.release(), version: os.version(), architecture: process.arch },
    directDrawDllSha256: digest(readFileSync(dllPath)), sourceCppSha256: digest(readFileSync(resolve(import.meta.dirname, 'export-original-overview-sampling.cpp'))),
    hresultCount: results.length, allHresults: 'S_OK', patterns: ['x%256', 'floor(x/256)', 'y%256', 'floor(y/256)'],
    originInvariant: true, observedCoordinateCount: cases.reduce((n, row) => n + row.sourceX.length + row.sourceY.length, 0),
    completeTilePixelChecks: cases.reduce((n, row) => n + row.destination[0] * row.destination[1], 0) };
} else { cases = saved.cases; observation = saved.observation; }
validateCases(cases);
if (saved && saved.observation.sourceCppSha256 !== digest(readFileSync(resolve(import.meta.dirname, 'export-original-overview-sampling.cpp')))) throw new Error('Probe source changed; re-observe before updating evidence');
const data = { formatVersion: 1, source, original, observation, cases, comparisons: comparisons(cases),
  limits: [
    'Modern Windows offscreen DirectDraw system-memory observation, not a Win9x GUI or historical driver capture.',
    'The observed coordinate arrays are the independent oracle. A truncated 16.16 step matches all original game sizes; 20/24/28-bit steps also match, so internal precision is not uniquely identified.',
    'This measures raw index sampling after the separate same-size GDI BMP-construction conversion. No palette is attached to the probe surfaces.',
    'Only sourceRect(0,0,640,480), the four original destination tile sizes, and two in-bounds destination origins each are covered. Other dimensions, clipping, cropping, effects, and hardware/video-memory surfaces remain unverified.',
  ] };
if (process.argv.includes('--check')) {
  // Re-observation may use a newer Windows build; compare behavior and original
  // parameters while retaining the saved platform provenance in the fixture.
  if (observedPath) data.observation = saved.observation;
  if (JSON.stringify(data) !== JSON.stringify(saved)) throw new Error('Original overview sampling evidence changed; inspect original bytes and raw observations before updating');
} else {
  if (!observedPath) throw new Error('Creating evidence requires --observe=RAW_JSONL and --dump=VS_DISASSEMBLY');
  writeFileSync(target, JSON.stringify(data, null, 2) + '\n');
}
console.log(JSON.stringify({ checked: process.argv.includes('--check'), sourceSha256: source.sha256, original: original.total,
  cases: cases.length, coordinateCount: observation.observedCoordinateCount, completeTilePixelChecks: observation.completeTilePixelChecks,
  centerFloorMismatchCount: data.comparisons.reduce((n, row) => n + row.formulas.centerFloor.mismatchCount, 0),
  fixed16MismatchCount: data.comparisons.reduce((n, row) => n + row.formulas.truncatedFixed16.mismatchCount, 0), fixture: target }));
