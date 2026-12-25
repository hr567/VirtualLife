// Recover the item-shop result loop without executing the reference game.
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { resolve } from 'node:path';

const root = resolve(import.meta.dirname, '../../..');
const source = resolve(root, 'research/original/N2Game.exe');
const target = resolve(root, 'tests/fixtures/original-shop-result.json');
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
function bytesAt(address, length) {
  const rva = address - imageBase;
  const section = sections.find(section => rva >= section.virtual && rva + length <= section.virtual + section.size);
  if (!section) throw new Error(`No original data at ${address.toString(16)}`);
  return binary.subarray(section.raw + rva - section.virtual, section.raw + rva - section.virtual + length);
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
    const bytes = Buffer.from(row.bytes, 'hex');
    if (!bytesAt(parseInt(row.address, 16), bytes.length).equals(bytes)) throw new Error(`Source bytes differ at ${row.address}`);
    return row;
  });
}
function pointedText(address) {
  const pointer = bytesAt(address, 4).readUInt32LE();
  const bytes = bytesAt(pointer, 512);
  return { pointerAddress: address.toString(16).toUpperCase().padStart(8, '0'),
    textAddress: pointer.toString(16).toUpperCase().padStart(8, '0'),
    text: new TextDecoder('gbk').decode(bytes.subarray(0, bytes.indexOf(0))) };
}
const waitMs = bytesAt(0x43a8de + 2, 4).readUInt32LE();
if (waitMs !== 2000 || bytesAt(0x43a8e6, 2).toString('hex') !== '0f87') throw new Error('Original result deadline is not strict >2000ms');
const evidence = {
  formatVersion: 1,
  source: { path: 'research/original/N2Game.exe', bytes: binary.length, sha256: createHash('sha256').update(binary).digest('hex') },
  method: 'Microsoft Visual Studio dumpbin /disasm; every recorded instruction checked against original PE bytes; no original process execution',
  result: { waitMs, comparison: 'strictlyGreater', releaseBounds: { x: 0, y: 0, width: 640, height: 480 }, keys: [] },
  messages: { purchased: pointedText(0x490260), insufficientMoney: pointedText(0x490264), capacityReached: pointedText(0x490270) },
  resultLoop: span(0x43a8d3, 0x43a912),
  ordinaryCapacity: span(0x43a9cc, 0x43aa05),
  ordinaryInsufficientMoney: span(0x43aa15, 0x43aa43),
  ordinaryPurchase: span(0x43aa66, 0x43aa85),
  careerCapacity: span(0x43ad2c, 0x43ad62),
  careerInsufficientMoney: span(0x43ad74, 0x43adc9),
  careerPurchase: span(0x43af07, 0x43af26),
  successfulResultState: [...span(0x43a98c, 0x43a9ac), ...span(0x43ab1c, 0x43ab37)],
  resultReturn: span(0x43afc6, 0x43b029),
  releaseHelper: span(0x459a20, 0x459a8a),
};
const content = JSON.stringify(evidence, null, 2) + '\n';
if (process.argv.includes('--check')) {
  if (readFileSync(target, 'utf8').replaceAll('\r\n', '\n') !== content) throw new Error('Original shop result evidence changed');
} else writeFileSync(target, content);
console.log(JSON.stringify({ checked: process.argv.includes('--check'), instructions: Object.values(evidence).filter(Array.isArray).reduce((sum, rows) => sum + rows.length, 0), sourceSha256: evidence.source.sha256, fixture: target }));
