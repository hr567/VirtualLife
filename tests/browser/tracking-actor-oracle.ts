// Source-art comparison for the original tracking actor FLCs; no product draw-list or pixels are used.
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
function targetFrames(resource:string,count:number,expectedWidth:number,expectedHeight:number,expectedOdd:number): Indexed[] {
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
  expect(frames).toHaveLength(count); expect(oddByteCommands).toBe(expectedOdd); return frames;
}


const specs=[['gbu01',2,53,103,0,'52e78cf49da772e3d3ee73c45c64d2d6835802584bbae6060bd487bfa640947f'],['gbu02',4,72,99,0,'7b2c1abbecd7d96c442d287d7ee630c70f10690d318ee0333744358b3bb8b2ad'],['gbu12',17,79,122,22,'89454e06d0e3c52175fa702cae4e665af8a2045add75d68ff6352a5861cbcf01'],['gbn02',4,79,122,0,'04a690fca8a2b5faa6451df2ba0b06483bc7fe9089e771e7bf7e00608ddf42be'],['gbu03',4,102,84,0,'f0f445d6565f539f4cd9736fac7bb3df41967f5b0a3389523455e07e7e752ef3'],['gbu10',4,102,83,0,'0c2b40a844a67d7948f8e5727a2bfc5f3b7849c459d5900dbf8f8eb234bea9ae']] as const;
const images:Record<string,Indexed[]>={};
for(const[name,count,w,h,odd,hash]of specs){const id='install/gbs/'+name+'.flc';expect(manifest.resources[id].sha256).toBe(hash);images[name]=targetFrames(id,count,w,h,odd);}
type Pose=readonly[name:string,frame:number,x:number,y:number];
const cases:Record<string,{step:number;expected:Pose;wrong:Pose;points:number}>={
 walk:{step:20,expected:['gbu02',1,441,220],wrong:['gbu02',1,440,220],points:461},
 'before-transform':{step:180,expected:['gbn02',1,561,200],wrong:['gbu12',0,560,200],points:347},
 'first-transform':{step:181,expected:['gbu12',0,560,200],wrong:['gbu12',0,559,200],points:449},
 'last-transform':{step:277,expected:['gbu12',16,464,200],wrong:['gbu02',0,463,220],points:469},
 'after-transform':{step:278,expected:['gbu02',0,463,220],wrong:['gbu02',0,462,220],points:449},
 'before-end':{step:319,expected:['gbu02',2,142,220],wrong:['gbu02',2,141,220],points:449},
 'last-reveal':{step:320,expected:['gbu02',2,141,220],wrong:['gbu01',0,140,220],points:595},
 'wait-standing':{step:0,expected:['gbu01',0,140,220],wrong:['gbu01',0,139,220],points:414},
};
export const revealSamples=Object.entries(cases).filter(([,v])=>v.step>0).map(([label,v])=>({label,step:v.step}));
function color(pose:Pose,x:number,y:number):number[]|null{const image=images[pose[0]]![pose[1]]!,xx=x-pose[2],yy=y-pose[3];if(xx<0||xx>=image.width||yy<0||yy>=image.height)return null;const i=image.indices[yy*image.width+xx]!;if(i===1)return null;return Array.from(image.palette.subarray(i*3,i*3+3),v=>v&252);}
export function compare(actual:Pixels,label:string):{points:number;mismatches:number;wrongPoseMismatches:number}{
 expect([actual.width,actual.height]).toEqual([640,480]);const c=cases[label]!;let points=0,mismatches=0,wrongPoseMismatches=0;
 for(let y=200;y<266;y++)for(let x=Math.max(0,c.expected[2]+10);x<Math.min(640,c.expected[2]+65);x++){
  const a=color(c.expected,x,y),b=color(c.wrong,x,y);if(!a||!b||a.every((v,k)=>v===b[k]))continue;points++;const at=(y*640+x)*4;
  if(a.some((v,k)=>actual.rgba[at+k]!==v))mismatches++;if(b.some((v,k)=>actual.rgba[at+k]!==v))wrongPoseMismatches++;
 }expect(points).toBe(c.points);return{points,mismatches,wrongPoseMismatches};
}
export function unchanged():void{for(const[p,h]of Object.entries(pins))expect(createHash('sha256').update(readFileSync(p)).digest('hex')).toBe(h);}
