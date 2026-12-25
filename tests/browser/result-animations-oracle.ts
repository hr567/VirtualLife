// Source-art comparison for original WIN and bonus FLCs; no product draw-list or pixels are used.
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
    assert.ok(size >= 16 && at + size <= data.length, 'Result outer frame bounds');
    if (magic === 0xf1fa) {
      const chunks = data.readUInt16LE(at + 6); let chunk = at + 16;
      for (let item = 0; item < chunks; item++) {
        const length = data.readUInt32LE(chunk), kind = data.readUInt16LE(chunk + 4), end = chunk + length;
        assert.ok(length >= 6 && end <= at + size, 'Result chunk bounds'); let p = chunk + 6;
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
            assert.equal(x, width, 'Result complete BRUN row');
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
        } else if (kind === 16) { assert.equal(end-p,width*height); indices.set(data.subarray(p,end)); p=end; } else assert.equal(kind, 18, 'Result only postage stamp metadata is ignored');
        assert.ok(p <= end); chunk = end;
      }
      assert.ok(chunk <= at + size); frames.push({ width, height, indices: indices.slice(), palette: palette.slice() });
    } else assert.equal(magic, 0xf100, 'Result prefix frame');
    at += size;
  }
  expect(frames).toHaveLength(count); expect(oddByteCommands).toBe(0); return frames;
}


expect(manifest.resources['install/hammer/win.flc'].sha256).toBe('064fa1ea41227e9959a0ade662379f4df8a966dc534a44bbe1f8c56c723637fe');
expect(manifest.resources['install/public/bonus/hambns.flc'].sha256).toBe('96e9d6272ab768aa8f481d0f2543406a672994308ef6ccef7251d704d408e888');
const animations={win:targetFrames('install/hammer/win.flc',5,224,46),bonus:targetFrames('install/public/bonus/hambns.flc',7,90,47)};
function bitmap(resource:string):(x:number,y:number)=>number[]{
  const b=asset(resource),w=b.readInt32LE(18),h=b.readInt32LE(22),stride=Math.ceil(w/4)*4,offset=b.readUInt32LE(10),pal=14+b.readUInt32LE(14);
  expect([b.readUInt16LE(28),b.readUInt32LE(30)]).toEqual([8,0]);
  return(x,y)=>{assert.ok(x>=0&&x<w&&y>=0&&y<h);const index=b[offset+(h-1-y)*stride+x]!;return[b[pal+index*4+2]!,b[pal+index*4+1]!,b[pal+index*4]!];};
}
const board=bitmap('install/hammer/bk.bmp');
interface Target {x:number;y:number;phase:number;impactUntil:number|null;impactPosition:[number,number];scoreFrame:number|null}
const impact=asset('install/hammer/bow.bmp');
function clearBoardPoint(x:number,y:number,targets:Target[]):boolean{
  // Domain positions only exclude active foreground layers; all expected
  // colors still come from original source files. Cursor is at (103,60).
  return !targets.some(target=>{
    const rectangles:number[][]=[];
    if(target.phase!==0)rectangles.push([target.x,target.y,124,85]);
    if(target.scoreFrame!==null)rectangles.push([target.x+35,target.y-20,43,25]);
    if(target.impactUntil!==null)rectangles.push([...target.impactPosition,impact.readInt32LE(18),impact.readInt32LE(22)]);
    for(const [left,top,w,h] of rectangles)
      if(x>=left!&&x<left!+w!&&y>=top!&&y<top!+h!)return true;
    return false;
  });
}
export function compare(actual:Pixels,kind:'win'|'bonus',frame:number,targets:Target[]):{points:number;mismatches:number;wrongFramePoints:number;wrongFrameMismatches:number} {
  expect([actual.width,actual.height]).toEqual([640,480]);
  const frames=animations[kind],source=frames[frame]!,other=frames[(frame+1)%frames.length]!;
  const [left,top]=kind==='win'?[213,179]:[242,204];
  let points=0,mismatches=0,wrongFramePoints=0,wrongFrameMismatches=0;
  for(let y=0;y<source.height;y++)for(let x=0;x<source.width;x++){
    const i=y*source.width+x,a=source.indices[i]!,b=other.indices[i]!;
    if(a===1&&!clearBoardPoint(left+x,top+y,targets))continue;
    // HAMDESC ends at y=194; both animation rectangles expose the board.
    const expected=a===1?board(left+x-102,top+y-59):Array.from(source.palette.subarray(a*3,a*3+3),v=>v&252),at=((top+y)*640+left+x)*4;
    points++;if(expected.some((v,c)=>actual.rgba[at+c]!==v))mismatches++;
    if(b!==1){const wrong=Array.from(other.palette.subarray(b*3,b*3+3),v=>v&252);if(expected.some((v,c)=>wrong[c]!==v)){wrongFramePoints++;if(wrong.some((v,c)=>actual.rgba[at+c]!==v))wrongFrameMismatches++;}}
  }
  expect(points).toBeGreaterThan(100);return {points,mismatches,wrongFramePoints,wrongFrameMismatches};
}
export function blank(actual:Pixels):{points:number;mismatches:number}{
  let mismatches=0;for(let y=179;y<225;y++)for(let x=213;x<437;x++){const at=(y*640+x)*4;if(actual.rgba[at]!==0||actual.rgba[at+1]!==0||actual.rgba[at+2]!==0)mismatches++;}
  return {points:224*46,mismatches};
}
export function unchanged():void{for(const [path,hash] of Object.entries(pins))expect(createHash('sha256').update(readFileSync(path)).digest('hex')).toBe(hash);}
