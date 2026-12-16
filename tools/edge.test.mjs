import { test } from 'node:test';
import assert from 'node:assert/strict';
import { serveObject } from '../edge/objects.js';
import { checkRelease, listedPacks, reusablePack } from './upload-edge.mjs';
import { verifyTarget } from './verify-edge.mjs';

test('preview and release cannot deploy each other’s Worker, domain or R2 bucket',()=>{
  const preview={name:'virtual-life-preview',domains:[],workersDev:true,previewUrls:true,
    env:{ART:{name:'virtual-life-preview-assets'}}};
  const release={name:'virtual-life',domains:['virtual-life.app'],workersDev:false,previewUrls:false,
    env:{ART:{name:'virtual-life-assets'}}};
  for(const [mode,expected,other] of [['preview',preview,release],['release',release,preview]]){
    verifyTarget(expected,mode);
    assert.throws(()=>verifyTarget(other,mode));
    for(const key of Object.keys(expected)){
      assert.throws(()=>verifyTarget({...expected,[key]:other[key]},mode));
    }
  }
  assert.throws(()=>verifyTarget({...release,domains:['virtual-life.app','example.com']},'release'));
  assert.throws(()=>verifyTarget(release,'unknown'));
});

const item={pack:'p',start:4,length:5,hash:'abc',type:'application/wasm'};
const bucket={get(key,{range:{offset,length}}) {
  assert.equal(key,'p');return {body:'leftHELLOright'.slice(offset,offset+length)};
}};
const read=(headers={}, method='GET',store=bucket)=>serveObject(new Request('https://test.invalid/asset',{headers,method}),store,item);
test('range requests cannot cross asset boundaries',async()=>{
  for(const [range,expected] of [['bytes=0-2','HEL'],['bytes=4-','O'],['bytes=-2','LO'],['bytes=1-20','ELLO']]){
    const r=await read({range});assert.equal(r.status,206);
    assert.equal(r.headers.get('content-length'),String(expected.length));assert.equal(await r.text(),expected);
  }
  for(const range of ['bytes=5-','bytes=1-0','bytes=-0','bytes=-','bytes=0-1,3-4']){
    assert.equal((await read({range})).status,416);
  }
});
test('immutable objects respect validators, methods, missing packs and MIME',async()=>{
  const all=await read();
  assert.equal(await all.text(),'HELLO'); assert.equal(all.headers.get('content-type'),'application/wasm');
  assert.equal((await read({'if-none-match':'"abc"'})).status,304);
  assert.equal((await read({},'HEAD')).body,null);
  assert.equal((await read({},'POST')).status,405);
  const missing=await read({},'GET',{get(){return null;}});
  assert.equal(missing.status,503); assert.equal(missing.headers.get('cache-control'),'no-store');
});

test('production requires a verified main commit and the selected CI run', () => {
  const sha = 'a'.repeat(40);
  const release = { GITHUB_ACTIONS: 'true', GITHUB_REF: 'refs/heads/main', GITHUB_EVENT_NAME: 'workflow_dispatch',
    GITHUB_SHA: sha, VERIFIED_RELEASE_SHA: sha };
  checkRelease(release);
  for (const key of Object.keys(release)) assert.throws(() => checkRelease({ ...release, [key]: undefined }));
  assert.throws(() => checkRelease({ ...release, GITHUB_EVENT_NAME: 'push' }));
  assert.throws(() => checkRelease({ ...release, VERIFIED_RELEASE_SHA: 'b'.repeat(40) }));
  const automatic = { ...release, GITHUB_EVENT_NAME:'workflow_run', TARGET:'production', TRIGGER_RUN:'23', CI_RUN:'23' };
  checkRelease(automatic);
  for (const change of [{ TARGET:'rollback-production' }, { TARGET:'preview' }, { TRIGGER_RUN:'' }, { CI_RUN:'24' }]) {
    assert.throws(() => checkRelease({ ...automatic, ...change }));
  }
});

test('incremental upload only skips packs with matching key, length and single-part digest', () => {
  const row = { key: 'abc.pack', size: 3, etag: '"900150983cd24fb0d6963f7d28e17f72"' };
  const data = Buffer.from('abc');
  for (const response of [[row], { result: [row] }, { objects: [{ ...row, key: undefined, name: row.key }] }]) {
    const index = listedPacks(response);
    assert.ok(reusablePack(index.get(row.key), data));
    assert.equal(reusablePack(index.get('other.pack'), data), false);
  }
  assert.equal(reusablePack(row, Buffer.from('xyz')), false);
  assert.equal(reusablePack({ ...row, size: 4 }, data), false);
  assert.equal(reusablePack({ ...row, etag: row.etag + '-2' }, data), false);
  assert.equal(reusablePack({}, data), false);
});
