import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const json=async file=>JSON.parse(await readFile(file,'utf8'));

test('each map, arena supplement and board has a valid painted atlas cell',async()=>{
  const catalog=await json('artwork/catalog.json');
  const ids=['park','study','social','business','acient','lost','play','desert',
    'tracking','hammer','firebee','fire','gas','fist','spiritSlots','final','choice'];
  const cells=new Set();
  for(const id of ids){
    const [name,cols=1,rows=1,index=0]=catalog[id];
    assert.match(name,/^[a-z]+$/);
    assert.ok(Number.isInteger(index)&&index>=0&&index<cols*rows);
    assert.ok(!cells.has(name+index),id);
    cells.add(name+index);
  }
});

test('story locations and careers use the authored sets for both endings',async()=>{
  const themes=await json('artwork/themes.json');
  assert.equal(themes.events.length,114);
  assert.equal(themes.careers.length,26);
  for(const id of [...themes.events,...themes.careers])assert.ok(Number.isInteger(id)&&id>=0&&id<16);
});

test('the browser adapter verifies style objects and only decodes approved formats',async()=>{
  const source=await readFile('web/platform.js','utf8');
  const start=source.indexOf('async styleAsset(');
  const end=source.indexOf('async init(',start);
  assert.ok(start>0&&end>start);
  const decoder=source.slice(start,end);
  assert.match(decoder,/await bank\.bytes/);
  assert.match(decoder,/new VerifiedAssets/);
  assert.ok(decoder.indexOf('await bank.bytes')<decoder.indexOf('createImageBitmap'));
  assert.doesNotMatch(source,/viewportCanvas\.getContext|\.putImageData\(/);
});
