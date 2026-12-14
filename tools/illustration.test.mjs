import { test } from 'node:test';
import assert from 'node:assert/strict';
import { expand } from '../web/illustration.js';
import { mapView } from '../web/graphics.js';

test('map projection follows the submitted unclipped tile and overview scale',()=>{
  const tile={id:'map-3',resource:'terrain',origin:[-211,-30,640,480]};
  const manifest={tiles:{terrain:['study',640,480,1,1],overview:['study',0,0,4,4]}};
  assert.deepEqual(mapView([tile],manifest),['study',851,510,1,1]);
  assert.deepEqual(mapView([{id:'overview-2',resource:'overview'}],manifest),['study',0,0,4,4]);
  assert.equal(mapView([],manifest),undefined);
});

test('HD silhouettes preserve transparent holes and isolated details',()=>{
  const data=new Uint32Array(9).fill(0xff8899cc);
  data[4]=0;
  const result=new Uint32Array(expand(new Uint8Array(data.buffer),3,3,true).buffer);
  assert.equal(result.length,36);
  for(let i=0;i<36;i++) assert.equal(result[i],[14,15,20,21].includes(i)?0:data[0]);
  assert.equal(data[4],0);
});
test('colour dithering is resolved for large artwork without bleeding into animation cels',()=>{
  const data=new Uint32Array(9).fill(0xff101010);
  data[4]=0xff303030;
  const at=(illustration)=>new Uint32Array(expand(new Uint8Array(data.buffer),3,3,illustration).buffer)[14];
  assert.equal(at(true),0xff202020);
  assert.equal(at(false),data[4]);
});
