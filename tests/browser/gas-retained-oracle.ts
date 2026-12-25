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
function targetFrames(resource:string,count:number,ew:number,eh:number): Indexed[] {
  const data = asset(resource), width = data.readUInt16LE(8), height = data.readUInt16LE(10);
  expect([data.readUInt16LE(4), data.readUInt16LE(6), width, height, data.readUInt16LE(12)]).toEqual([0xaf12, count, ew, eh, 8]);
  const indices = new Uint8Array(width * height), palette = new Uint8Array(768), frames: Indexed[] = [];
  let oddByteCommands = 0;
  for (let at = 128; at + 16 <= data.length && frames.length < count;) {
    const size = data.readUInt32LE(at), magic = data.readUInt16LE(at + 4);
    assert.ok(size >= 16 && at + size <= data.length, 'Gas outer frame bounds');
    if (magic === 0xf1fa) {
      const chunks = data.readUInt16LE(at + 6); let chunk = at + 16;
      for (let item = 0; item < chunks; item++) {
        const length = data.readUInt32LE(chunk), kind = data.readUInt16LE(chunk + 4), end = chunk + length;
        assert.ok(length >= 6 && end <= at + size, 'Gas chunk bounds'); let p = chunk + 6;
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
            assert.equal(x, width, 'Gas complete BRUN row');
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
        } else assert.equal(kind, 18, 'Gas only postage stamp metadata is ignored');
        assert.ok(p <= end); chunk = end;
      }
      assert.ok(chunk <= at + size); frames.push({ width, height, indices: indices.slice(), palette: palette.slice() });
    } else assert.equal(magic, 0xf100, 'Gas prefix frame');
    at += size;
  }
  expect(frames).toHaveLength(count); expect(oddByteCommands).toBe(0); return frames;
}


const frames=targetFrames('install/gas/gau06.flc',28,200,150),idle=targetFrames('install/gas/gau01.flc',1,117,148)[0]!;expect(manifest.resources['install/gas/gau06.flc'].sha256).toBe('42d9b34886c5a39dacdb6fc5f0d32e4076d7448c1ee382da2b66bd658d2cf35e');
function bitmap(id:string):(x:number,y:number)=>number[]{
 const b=asset(id),w=b.readInt32LE(18),h=b.readInt32LE(22),stride=Math.ceil(w/4)*4,offset=b.readUInt32LE(10),palette=14+b.readUInt32LE(14);
 expect([b.readUInt16LE(28),b.readUInt32LE(30)]).toEqual([8,0]);
 return(x,y)=>{assert.ok(x>=0&&y>=0&&x<w&&y<h);const i=b[offset+(h-1-y)*stride+x]!;return [b[palette+i*4+2]!,b[palette+i*4+1]!,b[palette+i*4]!];};
}
const board=bitmap('install/gas/gas01.bmp');

export function compare(actual:Pixels,frame:number,standing=false):{points:number;mismatches:number;wrongIdleMismatches:number;wrongResetMismatches:number}{
 let points=0,mismatches=0,wrongIdleMismatches=0,wrongResetMismatches=0;
 function color(image:Indexed,x:number,y:number,left:number,top:number,ground:number[]):number[]{
  if(x<left||y<top||x>=left+image.width||y>=top+image.height)return ground;
  const a=image.indices[(y-top)*image.width+x-left]!;return a===1?ground:Array.from(image.palette.subarray(a*3,a*3+3),v=>v&252);
 }
 for(let y=188;y<338;y++)for(let x=180;x<380;x++){
  if(x>=349&&y>=303)continue;const ground=board(x-101,y-51),yawn=color(frames[frame]!,x,y,180,188,ground),reset=color(frames[0]!,x,y,180,188,ground),stand=color(idle,x,y,222,188,ground);
  if(yawn.every((v,c)=>v===stand[c])||yawn.every((v,c)=>v===reset[c]))continue;
  const expected=standing?stand:yawn,at=(y*640+x)*4;points++;
  if(expected.some((v,c)=>actual.rgba[at+c]!==v))mismatches++;
  if(stand.some((v,c)=>actual.rgba[at+c]!==v))wrongIdleMismatches++;
  if(reset.some((v,c)=>actual.rgba[at+c]!==v))wrongResetMismatches++;
 }expect(points).toBeGreaterThan(100);return{points,mismatches,wrongIdleMismatches,wrongResetMismatches};
}
export function unchanged():void{for(const[path,hash]of Object.entries(pins))expect(createHash('sha256').update(readFileSync(path)).digest('hex')).toBe(hash);}
