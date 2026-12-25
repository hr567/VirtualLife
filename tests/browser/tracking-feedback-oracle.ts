// Source-art comparison for the original tracking feedback FLC; no product draw-list or pixels are used.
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
function targetFrames(resource:string,count:number,expectedWidth:number,expectedHeight:number): Indexed[] {
  const data = asset(resource), width = data.readUInt16LE(8), height = data.readUInt16LE(10);
  expect([data.readUInt16LE(4), data.readUInt16LE(6), width, height, data.readUInt16LE(12)]).toEqual([0xaf12, count, expectedWidth, expectedHeight, 8]);
  const indices = new Uint8Array(width * height), palette = new Uint8Array(768), frames: Indexed[] = [];
  let oddByteCommands = 0;
  for (let at = 128; at + 16 <= data.length && frames.length < count;) {
    const size = data.readUInt32LE(at), magic = data.readUInt16LE(at + 4);
    assert.ok(size >= 16 && at + size <= data.length, 'Tracking outer frame bounds');
    if (magic === 0xf1fa) {
      const chunks = data.readUInt16LE(at + 6); let chunk = at + 16;
      for (let item = 0; item < chunks; item++) {
        const length = data.readUInt32LE(chunk), kind = data.readUInt16LE(chunk + 4), end = chunk + length;
        assert.ok(length >= 6 && end <= at + size, 'Tracking chunk bounds'); let p = chunk + 6;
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
            assert.equal(x, width, 'Tracking complete BRUN row');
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
        } else if (kind === 16) { assert.equal(end-p,width*height); indices.set(data.subarray(p,end)); p=end; } else assert.equal(kind, 18, 'Tracking only postage stamp metadata is ignored');
        assert.ok(p <= end); chunk = end;
      }
      assert.ok(chunk <= at + size); frames.push({ width, height, indices: indices.slice(), palette: palette.slice() });
    } else assert.equal(magic, 0xf100, 'Tracking prefix frame');
    at += size;
  }
  expect(frames).toHaveLength(count); expect(oddByteCommands).toBe(696); return frames;
}


expect(manifest.resources['install/gbs/gbs05.flc'].sha256).toBe('336f4ec61077ed1f54623e017bad75adfbe3c9d2322d361759a4da152315582b');
const frames=targetFrames('install/gbs/gbs05.flc',3,433,348);
export function compare(actual:Pixels,frame:1|2):{points:number;mismatches:number;wrongFrameMismatches:number}{
 expect([actual.width,actual.height]).toEqual([640,480]);const a=frames[frame]!,b=frames[0]!;
 let points=0,mismatches=0,wrongFrameMismatches=0;
 // This fixed upper strip is above all five actors and outside HUD/cursor.
 // Expected colors come only from the original FLC, never product draw lists.
 for(let y=20;y<90;y++)for(let x=20;x<410;x++){
  const i=y*433+x,aa=a.indices[i]!,bb=b.indices[i]!;if(aa===1||bb===1)continue;
  const expected=Array.from(a.palette.subarray(aa*3,aa*3+3),v=>v&252),wrong=Array.from(b.palette.subarray(bb*3,bb*3+3),v=>v&252);
  if(expected.every((v,c)=>v===wrong[c]))continue;points++;const at=((51+y)*640+101+x)*4;
  if(expected.some((v,c)=>actual.rgba[at+c]!==v))mismatches++;if(wrong.some((v,c)=>actual.rgba[at+c]!==v))wrongFrameMismatches++;
 }expect(points).toBe(27300);return{points,mismatches,wrongFrameMismatches};
}
export function unchanged():void{for(const[p,h]of Object.entries(pins))expect(createHash('sha256').update(readFileSync(p)).digest('hex')).toBe(h);}
