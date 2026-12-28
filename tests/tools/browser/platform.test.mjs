import assert from 'node:assert/strict';
import { webcrypto } from 'node:crypto';
import test from 'node:test';
import { entryStyle, testInspectionView, waitForVideoFrame, createPlatform } from '../../../frontend/src/platform.js';
import { SaveStorage, sha256, validateSave, VerifiedAssets, LEGACY_CONTENT_IDS, SAVE_SLOTS, nativeBytes, installAudioContextTracking } from '../../../frontend/src/platform.js';
import { startNotifications } from '../../../frontend/src/notifications.js';

test('page notifications delay slow loads, expire once and yield to storage failures', t => {
  const previous = globalThis.window;
  const events = globalThis.window = new EventTarget();
  const animation = { currentTime: 1900 };
  const element = { hidden: true, textContent: '', style: { setProperty() {} }, getAnimations: () => [animation] };
  t.mock.timers.enable({ apis: ['setTimeout'] });
  const tick = ms => t.mock.timers.tick(ms);
  const emit = (name, detail) => events.dispatchEvent(new CustomEvent('virtual-life-' + name, { detail }));
  const stop = startNotifications(element);
  t.after(() => {
    stop();
    if (previous === undefined) delete globalThis.window;
    else globalThis.window = previous;
  });
  tick(999);
  assert.equal(element.hidden, true);
  tick(1);
  assert.match(element.textContent, /载入游戏引擎/);
  tick(1999);
  assert.equal(element.hidden, false);
  tick(1);
  assert.equal(element.hidden, true);
  tick(5000);
  assert.equal(element.hidden, true);
  emit('loading', false);
  emit('loading', true);
  tick(999);
  emit('loading', false);
  tick(1);
  assert.equal(element.hidden, true);
  emit('loading', true);
  tick(1000);
  assert.match(element.textContent, /准备下一幕/);
  emit('loading', false);
  assert.equal(element.hidden, true);
  emit('loading', true);
  tick(1000);
  emit('storage', true);
  assert.equal(animation.currentTime, 0);
  emit('loading', false);
  emit('loading', true);
  tick(2999);
  assert.match(element.textContent, /本地存档暂不可用/);
  tick(1);
  assert.equal(element.hidden, true);
  emit('storage', true);
  emit('storage', false);
  assert.equal(element.hidden, true);
  emit('loading', true);
  stop();
  emit('storage', true);
  tick(1000);
  assert.equal(element.hidden, true);
});

test('read-only inspection preserves u64 sentinels and requires an exact JSON copy for reimport', () => {
  const presentationJson='{"runtime":{"map":{"decorations":[{"interval":18446744073709551615,"delay":9007199254740993}],"clock":12}},"ratio":1.5,"zero":-0,"label":"18446744073709551615"}';
  const inspected=testInspectionView({id:8,domain:'{"state":{"turn":12}}',presentationJson});
  assert.equal(inspected.presentationJson,presentationJson);
  assert.equal(inspected.domain,'{"state":{"turn":12}}');
  const decoration=inspected.presentation.runtime.map.decorations[0];
  assert.equal(decoration.interval,18446744073709551615n);
  assert.equal(decoration.delay,9007199254740993n);
  assert.equal(inspected.presentation.runtime.map.clock,12);
  assert.equal(inspected.presentation.ratio,1.5);
  assert.ok(Object.is(inspected.presentation.zero,-0));
  assert.equal(inspected.presentation.label,'18446744073709551615');
  assert.ok(Object.isFrozen(inspected));assert.ok(Object.isFrozen(decoration));
  assert.throws(()=>{decoration.interval=0;},TypeError);
  assert.throws(()=>JSON.stringify(inspected.presentation),TypeError);
  // This is also the isolated-presentation browser test's reimport path.
  const copy=structuredClone(inspected.presentation);
  copy.runtime.sequence={cues:[]};
  const serialized=JSON.stringify(copy,(_key,value)=>typeof value==='bigint'?JSON.rawJSON(value.toString()):value);
  assert.match(serialized,/"interval":18446744073709551615/);
  assert.match(serialized,/"delay":9007199254740993/);
  assert.equal(testInspectionView({presentationJson:serialized}).presentation.runtime.map.decorations[0].interval,18446744073709551615n);
});

test('audio inspection exposes immutable observations without playback controls', () => {
  const tracks = [{ id:'map-music', entity:'12v1', resource:'cd/data/music/park.wav', serial:3, paused:true, positionMs:900 }];
  const stops = [{ id:'tracking-feedback-correct', entity:'14v1', resource:'install/sound/gb/gbsc02.wav', serial:4, originMs:0, positionMs:2120, empty:true, paused:false, reason:'scene-removed', appTimeMs:4000 }];
  const inspected = testInspectionView({ presentationJson:'{}', audio:tracks, audioStops:stops });
  assert.deepEqual(inspected.audio, tracks);
  assert.ok(Object.isFrozen(inspected.audio)); assert.ok(Object.isFrozen(inspected.audio[0]));
  assert.throws(() => { inspected.audio[0].paused=false; }, TypeError);
  assert.deepEqual(inspected.audioStops, stops);
  assert.ok(Object.isFrozen(inspected.audioStops)); assert.ok(Object.isFrozen(inspected.audioStops[0]));
  assert.throws(() => { inspected.audioStops[0].positionMs=0; }, TypeError);
  assert.throws(() => { inspected.audioStops.push(stops[0]); }, TypeError);
});

// Minimal transactional double: writes commit together after all queued
// requests, and aborts discard every mutation, including the backup rotation.
class TransactionalDatabase {
  stores = { saves: new Map(), settings: new Map(), migrations: new Map() };
  failSlot = null;
  transaction(name, mode) {
    const names=Array.isArray(name)?name:[name];
    const working=Object.fromEntries(names.map(key=>[key,new Map(structuredClone([...this.stores[key]]))]));
    let pending = 0, aborted = false;
    const transaction = {
      error: null,
      abort() {
        if (aborted) return;
        aborted = true; queueMicrotask(() => transaction.onabort?.());
      },
    };
    const operation = value => {
      pending++;
      const request = {};
      queueMicrotask(() => {
        if (!aborted) { request.result = value(); request.onsuccess?.(); }
        if (!--pending) queueMicrotask(() => {
          if (aborted || pending) return;
          if (mode === 'readwrite') for(const key of names) this.stores[key] = working[key];
          transaction.oncomplete?.();
        });
      });
      return request;
    };
    transaction.objectStore = name => ({
      get: key => operation(() => structuredClone(working[name].get(key))),
      getAllKeys: () => operation(() => [...working[name].keys()]),
      getAll: () => operation(() => structuredClone([...working[name].values()])),
      put: (value, key) => {
        if (value?.slot === this.failSlot) {
          this.failSlot = null; throw new DOMException('full', 'QuotaExceededError');
        }
        return operation(() => { working[name].set(key ?? value.slot ?? value.sourceSlot, structuredClone(value)); return key ?? value.slot ?? value.sourceSlot; });
      },
    });
    return transaction;
  }
}

const nativePayload = n => n.toString(16).padStart(2,'0').repeat(7980);
async function legacyRecord(slot='slot-1') {
  const payload=JSON.stringify({state:{player:{name:'旧角色'},turn:12}});
  return {slot,format:'virtual-life-bevy-save',version:1,contentId:LEGACY_CONTENT_IDS[0],
    savedAt:'2026-11-13T00:00:00Z',payload,checksum:await sha256(new TextEncoder().encode(payload))};
}
test('a listed slot token guards reads, exports and recovery before any backup is made', async () => {
  const db = new TransactionalDatabase(), storage = new SaveStorage(db);
  await storage.save('native-0', nativePayload(1), 'content');
  db.stores.saves.set('slot-1', await legacyRecord());
  const list = await storage.list('content');
  const token = list.slots[0].token;
  assert.equal((await storage.load('native-0','content',token)).payload, nativePayload(1));
  await storage.save('native-0', nativePayload(4), 'content');
  await assert.rejects(storage.load('native-0','content',token), /其他页面修改/);
  db.stores.saves.delete('native-0');
  await assert.rejects(storage.load('native-0','content',token), /其他页面修改/);
  db.stores.saves.get('slot-1').savedAt = '2040-01-01T00:00:00Z';
  await assert.rejects(storage.loadLegacy('slot-1','content',list.legacy[0].token), /其他页面修改/);
  assert.equal(db.stores.saves.size, 1);
});

test('exactly eight native slots persist independently and the autosave cannot be written', async()=>{
  const db=new TransactionalDatabase(), storage=new SaveStorage(db);
  assert.equal(SAVE_SLOTS.length,8);
  for(let slot=0;slot<8;slot++) await storage.save('native-'+slot,nativePayload(slot),'content');
  for(let slot=0;slot<8;slot++) assert.equal((await storage.load('native-'+slot)).payload,nativePayload(slot));
  assert.throws(()=>storage.save('slot-0',nativePayload(1),'content'),/无效/);
  assert.throws(()=>storage.save('native-8',nativePayload(1),'content'),/无效/);
  assert.equal(nativeBytes(nativePayload(7)).length,7980);
  assert.throws(()=>nativeBytes('00'.repeat(7979)),/7980/);
});
test('quota abort preserves native slot, migration source and migration marker atomically',async()=>{
  const db=new TransactionalDatabase(),storage=new SaveStorage(db),old=await legacyRecord();
  db.stores.saves.set(old.slot,old);
  await storage.save('native-0',nativePayload(1),'content');
  const before=structuredClone([...db.stores.saves]);
  db.failSlot='native-0';
  await assert.rejects(storage.save('native-0',nativePayload(2),'content',undefined,{name:'旧角色'},
    {sourceSlot:old.slot,sourceToken:JSON.stringify(old)}),/旧存档已保留/);
  assert.deepEqual([...db.stores.saves],before);assert.equal(db.stores.migrations.size,0);
  await storage.save('native-0',nativePayload(2),'content',undefined,{name:'旧角色'},
    {sourceSlot:old.slot,sourceToken:JSON.stringify(old)});
  assert.deepEqual(db.stores.saves.get(old.slot),old);assert.equal(db.stores.migrations.size,1);
  const list=await storage.list('content');assert.equal(list.legacy[0].migrated,true);
});
test('native import preserves file bytes and time, while corruption leaves the destination unchanged',async()=>{
  const db=new TransactionalDatabase(),storage=new SaveStorage(db);
  const record=await storage.save('native-3',nativePayload(4),'content');
  await storage.import('native-7',record,'content',null);
  assert.deepEqual(await storage.load('native-7'),{...record,slot:'native-7'});
  await assert.rejects(storage.import('native-7',{...record,payload:nativePayload(5)},'content'),/校验/);
  assert.deepEqual(await storage.load('native-7'),{...record,slot:'native-7'});
});
test('listing retains invalid legacy sources and stale destination or source prevents migration',async()=>{
  const db=new TransactionalDatabase(),storage=new SaveStorage(db),old=await legacyRecord('slot-0');
  db.stores.saves.set(old.slot,old);
  const listed=await storage.list('content');assert.equal(listed.slots.length,8);assert.equal(listed.legacyAutosave.valid,true);
  await storage.save('native-0',nativePayload(1),'content');
  await assert.rejects(storage.save('native-0',nativePayload(2),'content',listed.slots[0].token),/其他页面/);
  const sourceToken=JSON.stringify(old);db.stores.saves.get(old.slot).checksum='0'.repeat(64);
  await assert.rejects(storage.save('native-1',nativePayload(2),'content',null,null,{sourceSlot:old.slot,sourceToken}),/其他页面/);
  assert.equal(db.stores.saves.has('native-1'),false);assert.equal(db.stores.migrations.size,0);
  assert.equal((await storage.list()).legacyAutosave.valid,false);
});
test('legacy file backup is validated before preservation and never replaces a native slot',async()=>{
  const db=new TransactionalDatabase(),storage=new SaveStorage(db),old=await legacyRecord();
  const backup=await storage.archiveLegacy(old,'content');
  assert.equal(db.stores.saves.size,1);assert.match(backup.slot,/^legacy-file-/);
  assert.equal(backup.sourceToken,JSON.stringify(await storage.load(backup.slot)));
  await assert.rejects(storage.archiveLegacy({...old,payload:'tampered'},'content'),/校验/);
  await assert.rejects(storage.archiveLegacy({...old,contentId:'unknown'},'content'),/未知/);
  assert.equal(db.stores.saves.size,1);
});
test('queued native writes preserve order when the first checksum is delayed',async()=>{
  const db=new TransactionalDatabase(),storage=new SaveStorage(db),original=crypto.subtle.digest;
  let release,started;const waiting=new Promise(r=>release=r),hashing=new Promise(r=>started=r);
  crypto.subtle.digest=async function(algorithm,bytes){if(new TextDecoder().decode(bytes)===nativePayload(1)){started();await waiting;}return original.call(this,algorithm,bytes);};
  try{
    const first=storage.save('native-0',nativePayload(1),'content');await hashing;
    const second=storage.save('native-0',nativePayload(2),'content');assert.equal(db.stores.saves.size,0);
    release();await Promise.all([first,second]);assert.equal((await storage.load('native-0')).payload,nativePayload(2));
  }finally{release();crypto.subtle.digest=original;}
});

async function fixture(contents = ['original disc bytes']) {
  const objects = await Promise.all(contents.map(async (content, index) => {
    const bytes = typeof content === 'string' ? new TextEncoder().encode(content) : content;
    const hash = await sha256(bytes, webcrypto);
    return { sha256: hash, path: `assets/game/objects/${hash.slice(0, 2)}/${hash}.bin`, bytes: bytes.byteLength, data: bytes, resource: `resource-${index}` };
  }));
  const manifest = {
    formatVersion: 1,
    objects: objects.map(({ data: _data, resource: _resource, ...object }) => object),
    resources: Object.fromEntries(objects.map(object => [object.resource, { sha256: object.sha256 }])),
  };
  const storage = new Map();
  const fetches = [];
  const writes = [];
  const timers = new Map();
  let nextTimer = 1;
  const cache = {
    async match(url) { return storage.get(url)?.clone(); },
    async put(url, response) { writes.push(url); storage.set(url, response.clone()); },
    async delete(url) { return storage.delete(url); },
  };
  const environment = {
    crypto: webcrypto,
    caches: { async open() { return cache; } },
    document: { hidden: false },
    navigator: { onLine: true, connection: { saveData: false, effectiveType: '4g' } },
    setTimeout(callback) { const id = nextTimer++; timers.set(id, callback); return id; },
    clearTimeout(id) { timers.delete(id); },
    async fetch(url, options) {
      fetches.push({ url, options });
      const object = objects.find(object => url.endsWith(object.path));
      assert.ok(object, 'Only manifest object URLs may be fetched');
      return new Response(object.data.slice());
    },
  };
  const settle = () => new Promise(resolve => setImmediate(resolve));
  const flushTimers = () => { const callbacks = [...timers.values()]; timers.clear(); for (const callback of callbacks) callback(); };
  const assets = new VerifiedAssets(manifest, 'https://example.test/VirtualLife/', environment);
  return { assets, manifest, objects, storage, writes, fetches, environment, cache, flushTimers, settle };
}

test('legacy envelope checksum and exact content whitelist are required',async()=>{
  const record=await legacyRecord();
  assert.equal(await validateSave(record,'new-content',webcrypto),record);
  await assert.rejects(validateSave({...record,format:'virtual-life-web-save'},null,webcrypto),/格式/);
  await assert.rejects(validateSave({...record,contentId:'unknown'},null,webcrypto),/未知/);
  await assert.rejects(validateSave({...record,payload:'{}'},null,webcrypto),/校验/);
  await assert.rejects(validateSave({...record,savedAt:'invalid'},null,webcrypto),/格式/);
});

test('asset reads deduplicate downloads, verify persistence and return isolated byte buffers', async () => {
  const context = await fixture();
  const [left, right] = await Promise.all([context.assets.bytes('resource-0'), context.assets.bytes('resource-0')]);
  assert.equal(context.fetches.length, 1);
  assert.equal(context.writes.length, 1);
  assert.notEqual(left, right);
  new Uint8Array(left)[0] ^= 255;
  assert.deepEqual(new Uint8Array(await context.assets.bytes('resource-0')), context.objects[0].data);
  assert.deepEqual(new Uint8Array(right), context.objects[0].data);
  assert.equal(context.fetches[0].options.priority, 'high');
});

test('corrupt persistent cache is removed and refetched without trusting HTTP cache', async () => {
  const context = await fixture();
  const url = new URL(context.objects[0].path, 'https://example.test/VirtualLife/').href;
  context.storage.set(url, new Response('corrupt original disc bytes'));
  const result = await context.assets.bytes('resource-0');
  assert.deepEqual(new Uint8Array(result), context.objects[0].data);
  assert.equal(context.fetches[0].options.cache, 'reload');
  assert.equal(await sha256(await context.storage.get(url).arrayBuffer(), webcrypto), context.objects[0].sha256);
});

test('corrupt network resources are neither returned nor persisted', async () => {
  const context = await fixture();
  context.environment.fetch = async () => new Response('invalid resource');
  await assert.rejects(context.assets.bytes('resource-0'), /SHA-256/);
  assert.equal(context.storage.size, 0);
  context.environment.fetch = async (_url, options) => {
    assert.equal(options.cache, 'reload'); return new Response(context.objects[0].data);
  };
  assert.deepEqual(new Uint8Array(await context.assets.bytes('resource-0')), context.objects[0].data);
});

test('CacheStorage quota errors preserve online asset access', async () => {
  const context = await fixture(['first', 'second']);
  let writes = 0;
  context.cache.put = async () => { writes++; throw new DOMException('full', 'QuotaExceededError'); };
  assert.equal(new TextDecoder().decode(await context.assets.bytes('resource-0')), 'first');
  assert.equal(new TextDecoder().decode(await context.assets.bytes('resource-1')), 'second');
  assert.equal(writes, 1);
});

test('prefetched bytes are available in the same frame only after verification and stay isolated', async () => {
  const context = await fixture();
  const { assets, objects, flushTimers } = context;
  let respond;
  context.environment.fetch = (_url, options) => {
    assert.equal(options.priority, 'low');
    return new Promise(resolve => { respond = resolve; });
  };
  assets.prefetch(['resource-0']);
  flushTimers(); await context.settle();
  assert.equal(assets.cachedBytes('resource-0'), undefined);
  respond(new Response(objects[0].data));
  await assets.bytes('resource-0');
  const bytes = assets.cachedBytes('resource-0');
  assert.deepEqual(bytes, objects[0].data);
  bytes[0] ^= 255;
  assert.deepEqual(assets.cachedBytes('resource-0'), objects[0].data);
  assets.dispose();
  assert.equal(assets.cachedBytes('resource-0'), undefined);
});

test('a foreground reader joining a corrupt prediction retries once at high priority', async () => {
  const context = await fixture();
  const attempts = [];
  let respond;
  context.environment.fetch = (_url, options) => {
    attempts.push([options.priority, options.cache]);
    if (options.priority === 'low') return new Promise(resolve => { respond = resolve; });
    return Promise.resolve(new Response(context.objects[0].data));
  };
  context.assets.prefetch(['resource-0']);
  context.flushTimers(); await context.settle();
  const reading = context.assets.bytes('resource-0');
  respond(new Response('corrupt'));
  assert.deepEqual(new Uint8Array(await reading), context.objects[0].data);
  assert.deepEqual(attempts, [['low', 'default'], ['high', 'reload']]);
  assert.equal(context.writes.length, 1);
});

test('prefetch starts at most two requests and yields to a foreground request', async () => {
  const context = await fixture(['zero', 'one', 'two', 'three']);
  const pending = [];
  context.environment.fetch = (url, options) => new Promise(resolve => { pending.push({ url, options, resolve }); });
  context.assets.prefetch(['resource-0', 'resource-1', 'resource-2']);
  context.flushTimers(); await context.settle();
  assert.equal(pending.length, 2);
  assert.ok(pending.every(item => item.options.priority === 'low'));
  const foreground = context.assets.bytes('resource-3'); await context.settle();
  assert.equal(pending.length, 3);
  assert.equal(pending[2].options.priority, 'high');
  pending[0].resolve(new Response(context.objects[0].data));
  await context.settle(); await context.settle(); context.flushTimers(); await context.settle();
  assert.equal(pending.length, 3, 'No new background work while the foreground read is pending');
  pending[2].resolve(new Response(context.objects[3].data)); await foreground;
  context.flushTimers(); await context.settle();
  assert.equal(pending.length, 4);
  pending[1].resolve(new Response(context.objects[1].data));
  pending[3].resolve(new Response(context.objects[2].data));
  await context.settle(); context.assets.dispose();
});

test('hidden, offline, data-saving and slow connections pause background starts', async () => {
  for (const pause of ['hidden', 'offline', 'saveData', '2g']) {
    const context = await fixture();
    if (pause === 'hidden') context.environment.document.hidden = true;
    if (pause === 'offline') context.environment.navigator.onLine = false;
    if (pause === 'saveData') context.environment.navigator.connection.saveData = true;
    if (pause === '2g') context.environment.navigator.connection.effectiveType = '2g';
    context.assets.prefetch(['resource-0']); context.flushTimers(); await context.settle();
    assert.equal(context.fetches.length, 0, pause);
    context.environment.document.hidden = false; context.environment.navigator.onLine = true;
    context.environment.navigator.connection = { saveData: false, effectiveType: '4g' };
    context.assets.schedule(); context.flushTimers(); await context.settle(); await context.settle();
    assert.equal(context.fetches.length, 1, `${pause} resumes`);
    context.assets.dispose();
  }
});

test('unregistered references never trigger network reads', async () => {
  const context = await fixture();
  await assert.rejects(context.assets.bytes({ path: '../outside.bin' }), /没有/);
  await assert.rejects(context.assets.bytes({ sha256: '0'.repeat(64) }), /没有/);
  assert.equal(context.fetches.length, 0);
});

test('raw memory cache evicts least-recently-used data above 32 MiB', async () => {
  const first = new Uint8Array(17 * 1024 * 1024).fill(1);
  const second = new Uint8Array(17 * 1024 * 1024).fill(2);
  const context = await fixture([first, second]);
  context.environment.caches = undefined;
  await context.assets.bytes('resource-0');
  context.assets.prefetch(['resource-0', 'resource-1']);
  context.flushTimers(); await context.settle();
  assert.equal(context.fetches.length, 1, 'a speculative tail cannot evict the first choice');
  await context.assets.bytes('resource-1');
  await context.assets.bytes('resource-0');
  assert.equal(context.fetches.length, 3);
});

test('recovering a legacy slot snapshots its bytes so another tab cannot strand continued progress', async()=>{
  const db=new TransactionalDatabase(),storage=new SaveStorage(db),old=await legacyRecord();
  db.stores.saves.set(old.slot,old);
  const snapshot=await storage.loadLegacy(old.slot,'content');
  assert.equal(snapshot.originSlot,old.slot);
  assert.equal(snapshot.originToken,JSON.stringify(old));
  assert.match(snapshot.slot,/^legacy-file-/);
  const changed={...old,savedAt:'2040-01-01T00:00:00Z'};
  db.stores.saves.set(old.slot,changed);
  await storage.save('native-0',nativePayload(3),'content',null,null,{
    sourceSlot:snapshot.slot,sourceToken:snapshot.sourceToken,
    originSlot:snapshot.originSlot,originToken:snapshot.originToken,
  });
  assert.deepEqual(db.stores.saves.get(old.slot),changed);
  assert.equal((await storage.load(snapshot.slot)).payload,old.payload);
  assert.equal((await storage.list()).legacy[0].migrated,false);
  db.stores.saves.set(old.slot,old);
  assert.equal((await storage.list()).legacy[0].migrated,true);
});
test('exit cancels active resource fetches and never starts queued prefetches', async()=>{
  const context=await fixture(['a','b','c']);
  let started;const pending=new Promise(resolve=>started=resolve);
  context.environment.fetch=(_url,{signal})=>new Promise((resolve,reject)=>{
    started();signal.addEventListener('abort',()=>reject(signal.reason),{once:true});
  });
  const reading=context.assets.bytes('resource-0');
  await pending;
  context.assets.prefetch(['resource-1','resource-2']);
  context.assets.dispose();
  await assert.rejects(reading);
  context.flushTimers();await context.settle();
  await assert.rejects(context.assets.bytes('resource-1'),/取消/);
});

test('identical legacy payloads in separate slots retain separate migration completion markers',async()=>{
  const db=new TransactionalDatabase(),storage=new SaveStorage(db),a=await legacyRecord('slot-1'),b={...a,slot:'slot-2'};
  for(const record of [a,b])db.stores.saves.set(record.slot,record);
  for(const [index,record] of [a,b].entries()){
    const snapshot=await storage.loadLegacy(record.slot,'content');
    await storage.save('native-'+index,nativePayload(index),'content',null,null,{
      sourceSlot:snapshot.slot,sourceToken:snapshot.sourceToken,originSlot:snapshot.originSlot,originToken:snapshot.originToken,
    });
  }
  const list=await storage.list();
  assert.deepEqual(list.legacy.slice(0,2).map(row=>row.migrated),[true,true]);
  assert.equal(db.stores.migrations.size,2);
});

test('a legacy backup quota error rejects before recovery and leaves every original record intact',async()=>{
  const db=new TransactionalDatabase(),storage=new SaveStorage(db),old=await legacyRecord();
  db.stores.saves.set(old.slot,old);
  db.failSlot='legacy-file-'+old.checksum;
  await assert.rejects(storage.loadLegacy(old.slot,'content'),/无法建立迁移备份/);
  assert.deepEqual([...db.stores.saves.values()],[old]);assert.equal(db.stores.migrations.size,0);
});


test('repeated teardown calls share one asynchronous AudioContext close',async()=>{
  const registry=Symbol.for('virtual-life-bevy.audio-contexts');
  const previous=Object.getOwnPropertyDescriptor(globalThis,'AudioContext');
  const previousRegistry=Object.getOwnPropertyDescriptor(globalThis,registry);
  class NativeAudio extends EventTarget {
    state='running'; calls=0; finish;
    close(){
      this.calls++;
      if(this.state==='closed')return Promise.reject(new Error('Cannot close a closed AudioContext.'));
      return new Promise(resolve=>{this.finish=()=>{this.state='closed';this.dispatchEvent(new Event('statechange'));resolve();};});
    }
  }
  try{
    delete globalThis[registry];globalThis.AudioContext=NativeAudio;
    installAudioContextTracking();
    const context=new globalThis.AudioContext();
    const bridge=context.close(),engine=context.close();
    assert.equal(bridge,engine);assert.equal(context.calls,1);
    context.finish();await Promise.all([bridge,engine]);await context.close();
    assert.equal(context.calls,1);assert.equal(globalThis[registry].size,0);
  }finally{
    if(previous)Object.defineProperty(globalThis,'AudioContext',previous);else delete globalThis.AudioContext;
    if(previousRegistry)Object.defineProperty(globalThis,registry,previousRegistry);else delete globalThis[registry];
  }
});

test('audio availability distinguishes a suspended device, missing output and a failed unlock', async () => {
  const registry = Symbol.for('virtual-life-bevy.audio-contexts');
  const saved = new Map(['window', 'document', registry].map(key => [key, Object.getOwnPropertyDescriptor(globalThis, key)]));
  let platform;
  try {
    globalThis.window = new EventTarget();
    globalThis.document = Object.assign(new EventTarget(), {
      baseURI: 'http://localhost/VirtualLife/', hidden: false, querySelector: () => null,
    });
    globalThis[registry] = new Set();
    let next;
    platform = createPlatform(event => { if (event.id === 9) next(event); });
    const unlock = () => new Promise(resolve => { next = resolve; platform.request(9, 'audioUnlock', {}); });
    assert.deepEqual((await unlock()).value, { state: 'suspended', audioDeviceAvailable: false });
    const context = { state: 'suspended', async resume() {} };
    globalThis[registry].add(context);
    assert.deepEqual((await unlock()).value, { state: 'suspended', audioDeviceAvailable: true },
      'Autoplay suspension does not mean there is no device; pending PCM must be retained');
    context.resume = async () => { context.state = 'running'; };
    assert.deepEqual((await unlock()).value, { state: 'running', audioDeviceAvailable: true });
    context.state = 'suspended';
    context.resume = async () => { throw new Error('device temporarily unavailable'); };
    const failed = await unlock();
    assert.equal(failed.value, null, 'A rejected unlock must not assert absent hardware');
    assert.match(failed.error, /temporarily unavailable/);
    context.state = 'closed';
    assert.deepEqual((await unlock()).value, { state: 'suspended', audioDeviceAvailable: false },
      'A closed context cannot keep the presentation waiting for device completion');
  } finally {
    platform?.dispose();
    for (const [key, descriptor] of saved) {
      if (descriptor) Object.defineProperty(globalThis, key, descriptor); else delete globalThis[key];
    }
  }
});

function frameReadinessFixture() {
  const page = Object.assign(new EventTarget(), { hidden: false });
  const callbacks = new Map(), timers = new Map(), animations = new Map();
  let serial = 0, now = 0;
  const video = Object.assign(new EventTarget(), {
    ownerDocument: page,
    requestVideoFrameCallback(callback) { const id = ++serial; callbacks.set(id, callback); return id; },
    cancelVideoFrameCallback(id) { callbacks.delete(id); },
  });
  const environment = {
    setTimeout(callback, delay) { const id = ++serial; timers.set(id, { callback, at: now + delay }); return id; },
    clearTimeout(id) { timers.delete(id); },
    requestAnimationFrame(callback) { const id = ++serial; animations.set(id, callback); return id; },
    cancelAnimationFrame(id) { animations.delete(id); },
  };
  return {
    video, page, callbacks, timers, animations, environment,
    present(mediaTime) { const pending = [...callbacks.values()]; callbacks.clear(); for (const callback of pending) callback(now, { mediaTime }); },
    render() { const pending = [...animations.values()]; animations.clear(); for (const callback of pending) callback(now); },
    advance(milliseconds) {
      now += milliseconds;
      for (const [id, timer] of [...timers]) if (timer.at <= now) { timers.delete(id); timer.callback(); }
    },
  };
}

test('video seek completion cannot publish a stale compositor frame', async () => {
  const fixture = frameReadinessFixture(); let finished = false;
  const waiting = waitForVideoFrame(fixture.video, { frame: 1, fps: 24, event: 'seeked', action() {
    assert.equal(fixture.callbacks.size, 1, 'register before the seek starts');
    fixture.video.dispatchEvent(new Event('seeked'));
  } }, fixture.environment).then(() => { finished = true; });
  fixture.present(0); await Promise.resolve(); assert.equal(finished, false);
  fixture.present(0.042); await waiting; // Quantized WebM PTS for frame 1.
  assert.equal(finished, true); assert.equal(fixture.callbacks.size, 0); assert.equal(fixture.timers.size, 0);
  fixture.page.dispatchEvent(new Event('visibilitychange')); assert.equal(fixture.timers.size, 0);
});

test('video readiness waits for media data and releases callbacks on cancellation or decode error', async () => {
  const fixture = frameReadinessFixture(), controller = new AbortController(); let finished = false;
  const waiting = waitForVideoFrame(fixture.video, { frame: 0, fps: 24, event: 'loadeddata', signal: controller.signal }, fixture.environment);
  void waiting.then(() => { finished = true; }, () => {});
  fixture.present(0); await Promise.resolve(); assert.equal(finished, false);
  controller.abort(); await assert.rejects(waiting, /取消/);
  assert.equal(fixture.callbacks.size, 0); assert.equal(fixture.timers.size, 0);
  const failed = waitForVideoFrame(fixture.video, { frame: 2, fps: 24, event: 'seeked' }, fixture.environment);
  fixture.video.error = { message: 'broken stream' }; fixture.video.dispatchEvent(new Event('error'));
  await assert.rejects(failed, /broken stream/);
  assert.equal(fixture.callbacks.size, 0); assert.equal(fixture.timers.size, 0);
  let started = false;
  await assert.rejects(waitForVideoFrame(fixture.video, { frame: 0, fps: 24, event: 'loadeddata', signal: controller.signal, action() { started = true; } }, fixture.environment), /取消/);
  assert.equal(started, false);
});

test('background video waits do not time out until rendering has resumed for thirty seconds', async () => {
  const fixture = frameReadinessFixture(); let rejected = false;
  const waiting = waitForVideoFrame(fixture.video, { frame: 279, fps: 24, event: 'seeked' }, fixture.environment);
  void waiting.catch(() => { rejected = true; });
  fixture.advance(29_999); fixture.page.hidden = true; fixture.page.dispatchEvent(new Event('visibilitychange'));
  fixture.advance(90_000); await Promise.resolve(); assert.equal(rejected, false);
  fixture.page.hidden = false; fixture.page.dispatchEvent(new Event('visibilitychange'));
  fixture.advance(29_999); await Promise.resolve(); assert.equal(rejected, false);
  fixture.advance(1); await assert.rejects(waiting, /超时/);
  assert.equal(fixture.callbacks.size, 0); assert.equal(fixture.timers.size, 0);
});

test('video fallback waits through presentation and cancels its animation callback', async () => {
  const fixture = frameReadinessFixture(); fixture.video.requestVideoFrameCallback = undefined;
  let finished = false;
  const waiting = waitForVideoFrame(fixture.video, { frame: 1, fps: 24, event: 'seeked' }, fixture.environment).then(() => { finished = true; });
  fixture.video.dispatchEvent(new Event('seeked')); fixture.render(); await Promise.resolve(); assert.equal(finished, false);
  fixture.render(); await waiting; assert.equal(finished, true);
  const controller = new AbortController();
  const cancelled = waitForVideoFrame(fixture.video, { frame: 2, fps: 24, event: 'seeked', signal: controller.signal }, fixture.environment);
  fixture.video.dispatchEvent(new Event('seeked')); assert.equal(fixture.animations.size, 1);
  controller.abort(); await assert.rejects(cancelled, /取消/);
  assert.equal(fixture.animations.size, 0); assert.equal(fixture.timers.size, 0);
});

test('graphics modes are exact paths relative to the application root', () => {
  for (const base of ['/', '/VirtualLife/']) {
    for (const suffix of ['', 'index.html', '3D', 'nested/3d', '3d/other', '2dhd-extra']) {
      assert.equal(entryStyle(base + suffix, base), '2d');
    }
    for (const style of ['2dhd','3d']) {
      for (const suffix of ['', '/', '.html']) assert.equal(entryStyle(base + style + suffix,base),style);
    }
  }
  assert.equal(entryStyle('/3d','/VirtualLife/'),'2d');
});
