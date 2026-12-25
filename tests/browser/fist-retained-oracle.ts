// Source-art comparison for the retained boss04 FLC; no product draw-list or pixels are used.
import { expect } from '@playwright/test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync } from '../support/resources';
import { type Pixels } from './images';
export const pins: Record<string, string> = {};
function bytes(path: string): Buffer { const b = readFileSync(path); pins[path] = createHash('sha256').update(b).digest('hex'); return b; }
const manifest = JSON.parse(bytes('assets/manifest.json').toString('utf8'));
function asset(id: string): Buffer {
  const hash = manifest.resources[id].sha256;
  const object = manifest.objects.find((o: {sha256:string}) => o.sha256 === hash);
  const data = bytes(object.path); expect(pins[object.path]).toBe(hash); return data;
}
interface Indexed { width: number; height: number; indices: Uint8Array; palette: Uint8Array }
function targetFrames(): Indexed[] {
  const data = asset('install/fistgame/boss04.flc'), width = data.readUInt16LE(8), height = data.readUInt16LE(10);
  expect([data.readUInt16LE(4), data.readUInt16LE(6), width, height, data.readUInt16LE(12)]).toEqual([0xaf12, 4, 160, 120, 8]);
  const indices = new Uint8Array(width * height), palette = new Uint8Array(768), frames: Indexed[] = [];
  let oddByteCommands = 0;
  for (let at = 128; at + 16 <= data.length && frames.length < 4;) {
    const size = data.readUInt32LE(at), magic = data.readUInt16LE(at + 4);
    assert.ok(size >= 16 && at + size <= data.length, 'Fist outer frame bounds');
    if (magic === 0xf1fa) {
      const chunks = data.readUInt16LE(at + 6); let chunk = at + 16;
      for (let item = 0; item < chunks; item++) {
        const length = data.readUInt32LE(chunk), kind = data.readUInt16LE(chunk + 4), end = chunk + length;
        assert.ok(length >= 6 && end <= at + size, 'Fist chunk bounds'); let p = chunk + 6;
        const byte = (): number => { assert.ok(p < end); return data.readUInt8(p++); };
        const signed = (): number => { assert.ok(p < end); return data.readInt8(p++); };
        const word = (): number => { assert.ok(p + 2 <= end); const value = data.readUInt16LE(p); p += 2; return value; };
        if (kind === 4) {
          const packets = word(); let color = 0;
          for (let packet = 0; packet < packets; packet++) {
            color += byte(); const count = byte() || 256; assert.ok(color + count <= 256);
            for (let i = 0; i < count * 3; i++) palette[color * 3 + i] = byte(); color += count;
          }
        } else if (kind === 15) {
          for (let y = 0; y < height; y++) {
            const packets = byte(); let x = 0;
            for (let packet = 0; packet < packets; packet++) {
              const count = signed(); assert.notEqual(count, 0); assert.ok(x + Math.abs(count) <= width);
              if (count > 0) { const value = byte(); indices.fill(value, y * width + x, y * width + x + count); x += count; }
              else for (let i = 0; i < -count; i++) indices[y * width + x++] = byte();
            }
            assert.equal(x, width, 'Fist complete BRUN row');
          }
        } else if (kind === 7) {
          const lines = word(); let y = 0;
          for (let line = 0; line < lines; line++) {
            let command = word(); while ((command & 0xc000) === 0xc000) { y += 65536 - command; command = word(); }
            let last: number | null = null;
            if ((command & 0xc000) === 0x8000) { oddByteCommands++; last = command & 255; command = word(); }
            assert.equal(command & 0xc000, 0); assert.ok(y < height); let x = 0;
            for (let packet = 0; packet < command; packet++) {
              x += byte(); const count = signed(); assert.ok(x + Math.abs(count) * 2 <= width);
              if (count < 0) { const a = byte(), b = byte(); for (let i = 0; i < -count; i++) { indices[y * width + x++] = a; indices[y * width + x++] = b; } }
              else for (let i = 0; i < count * 2; i++) indices[y * width + x++] = byte();
            }
            if (last !== null) indices[y * width + width - 1] = last; y++;
          }
        } else assert.equal(kind, 18, 'Fist only postage stamp metadata is ignored');
        assert.ok(p <= end); chunk = end;
      }
      assert.ok(chunk <= at + size); frames.push({ width, height, indices: indices.slice(), palette: palette.slice() });
    } else assert.equal(magic, 0xf100, 'Fist prefix frame');
    at += size;
  }
  expect(frames).toHaveLength(4); expect(oddByteCommands).toBe(0); return frames;
}

const frames = targetFrames();
expect(manifest.resources['install/fistgame/boss04.flc'].sha256).toBe('9fe047bd1f82d217bb0a453498b317974c9af6ca1e06944169b36d61c59c8b7f');
const front = asset('install/fistgame/back1.bmp');
expect([front.readUInt16LE(28),front.readUInt32LE(30)]).toEqual([8,0]);
const frontWidth = front.readInt32LE(18), frontHeight = front.readInt32LE(22), stride = Math.ceil(frontWidth/4)*4;
const frontPixel = (x: number,y: number): number => front[front.readUInt32LE(10)+(frontHeight-1-y)*stride+x]!;
expect(frontPixel(0,0)).toBe(1);
// Native FLC and foreground BMP both use key=1. Exclude all later layers,
// including the possible ping bitmap, while retaining every differing pixel.
export function compare(actual: Pixels, targetX: number, frame: 0|3): { points: number; mismatches: number; wrongFrameMismatches: number } {
  expect([actual.width,actual.height]).toEqual([640,480]);
  const source = frames[frame]!, other = frames[frame===0?3:0]!;
  let points=0,mismatches=0,wrongFrameMismatches=0;
  for(let y=0;y<source.height;y++)for(let x=0;x<source.width;x++){
    const px=targetX+x,py=145+y,i=y*source.width+x,a=source.indices[i]!,b=other.indices[i]!;
    if(a===1||b===1||px<101||px>=534||py<51||py>=399||frontPixel(px-101,py-51)!==1)continue;
    if(px>=targetX+50&&px<targetX+110&&py>=199&&py<249)continue;
    const expected=Array.from(source.palette.subarray(a*3,a*3+3),v=>v&252);
    const wrong=Array.from(other.palette.subarray(b*3,b*3+3),v=>v&252);
    if(expected.every((v,c)=>v===wrong[c]))continue;
    points++;
    const at=(py*640+px)*4;
    if(expected.some((v,c)=>actual.rgba[at+c]!==v))mismatches++;
    if(wrong.some((v,c)=>actual.rgba[at+c]!==v))wrongFrameMismatches++;
  }
  expect(points).toBeGreaterThan(100); return {points,mismatches,wrongFrameMismatches};
}
export function unchanged(): void { for(const [path,hash] of Object.entries(pins)) expect(createHash('sha256').update(readFileSync(path)).digest('hex')).toBe(hash); }
