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
  const original=(await json('assets/catalog/events.json')).backgrounds.records;
  assert.deepEqual(Object.keys(themes.events).sort(),original.map(r=>r.text.toLowerCase()).sort());
  assert.equal(themes.careers.length,26);
  const cells=new Set();
  for(const {art:[file,columns,rows,index]} of Object.values(themes.locations)){
    assert.ok(Number.isInteger(index)&&index>=0&&index<columns*rows);
    assert.ok(!cells.has(file+'/'+index));
    cells.add(file+'/'+index);
  }
  for(const {place,prop,title} of [...Object.values(themes.events),...themes.careers]){
    assert.ok(themes.locations[place] && title);
    assert.ok(Number.isInteger(prop)&&prop>=0&&prop<12);
  }
  assert.equal(themes.events['bg228.bmp'].place,'bank');
  assert.equal(themes.events['bg248.bmp'].place,'rail');
  assert.equal(themes.events['bg242.bmp'].place,'peak');
  assert.equal(themes.events['bg230.bmp'].place,'chapel');
  const {careers}=await json('assets/catalog/rules.json');
  assert.deepEqual(themes.careers.slice(0,24).map(c=>c.title),careers.map(c=>c.name));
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
