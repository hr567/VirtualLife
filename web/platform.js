/** Browser services for the Bevy client. No game rules or visible game rendering live here. */
const SAVE_DATABASE = 'virtual-life-bevy';
const LEGACY_FORMAT = 'virtual-life-bevy-save';
const SAVE_FORMAT = 'virtual-life-native-save';
export const LEGACY_CONTENT_IDS = Object.freeze(['714096cc73b463bffcfcae9a45f3166c5197068b3df432bc1bd8e8ecc3875e22']);
export const SAVE_DATABASE_VERSION = 3;
export const SAVE_SLOTS = Object.freeze(Array.from({ length: 8 }, (_, index) => `native-${index}`));
export const LEGACY_SLOTS = Object.freeze(Array.from({ length: 9 }, (_, index) => `slot-${index}`));
const checkSlot = slot => { if (!SAVE_SLOTS.includes(slot)) throw new Error('无效的原版存档槽。'); };
const recordToken = record => record ? JSON.stringify(record) : null;
const OBJECT_CACHE = 'virtual-life-disc-v1';
const MEMORY_LIMIT = 32 * 1024 * 1024;
const AUDIO_CONTEXTS = Symbol.for('virtual-life-bevy.audio-contexts');
const audioDeviceAvailable = () => [...(globalThis[AUDIO_CONTEXTS] ?? [])].some(context => context.state !== 'closed');
const saveOpenings = new WeakMap();

export function installAudioContextTracking() {
  if (globalThis[AUDIO_CONTEXTS]) return;
  const contexts = new Set();
  globalThis[AUDIO_CONTEXTS] = contexts;
  for (const name of ['AudioContext', 'webkitAudioContext']) {
    const Constructor = globalThis[name];
    if (!Constructor) continue;
    globalThis[name] = new Proxy(Constructor, {
      construct(target, args) {
        const context = Reflect.construct(target, args);
        // AppExit drops CPAL while the browser exit bridge also stops audio.
        // Share one close operation so either teardown order is safe.
        const close = context.close.bind(context);
        let closing;
        context.close = () => {
          if (closing) return closing;
          if (context.state === 'closed') return Promise.resolve();
          return closing = close();
        };
        contexts.add(context);
        context.addEventListener('statechange', () => {
          if (context.state === 'closed') contexts.delete(context);
        });
        return context;
      },
    });
  }
}
const failure = error => error instanceof Error ? error.message : String(error);
const request = operation => new Promise((resolve, reject) => {
  operation.onsuccess = () => resolve(operation.result);
  operation.onerror = () => reject(operation.error ?? new Error('浏览器存储读取失败。'));
});
const transactionDone = transaction => new Promise((resolve, reject) => {
  transaction.oncomplete = () => resolve();
  transaction.onabort = transaction.onerror = () => reject(transaction.error ?? new Error('存档事务失败，原存档已保留。'));
});
export async function sha256(bytes, cryptoApi = globalThis.crypto) {
  const digest = await cryptoApi.subtle.digest('SHA-256', bytes);
  return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
}
export function nativeBytes(payload) {
  if (typeof payload !== 'string' || !/^[0-9a-f]{15960}$/.test(payload)) throw new Error('原版存档必须为 7980 字节。');
  return Uint8Array.from(payload.match(/../g), byte => Number.parseInt(byte, 16));
}
export async function validateSave(record, contentId, cryptoApi = globalThis.crypto) {
  if (!record || ![SAVE_FORMAT, LEGACY_FORMAT].includes(record.format) || record.version !== 1 ||
      typeof record.payload !== 'string' || typeof record.contentId !== 'string' ||
      typeof record.savedAt !== 'string' || !Number.isFinite(Date.parse(record.savedAt)) ||
      !/^[0-9a-f]{64}$/.test(record.checksum ?? '')) {
    throw new Error('不支持的存档格式。');
  }
  if (record.format === LEGACY_FORMAT) {
    if (!LEGACY_CONTENT_IDS.includes(record.contentId)) throw new Error('此旧网页存档对应未知的游戏资源版本。');
  } else {
    nativeBytes(record.payload);
  }
  if (await sha256(new TextEncoder().encode(record.payload), cryptoApi) !== record.checksum) {
    throw new Error('存档校验失败，请尝试上一份备份。');
  }
  return record;
}
export class SaveStorage {
  #writes = Promise.resolve();
  constructor(database) { this.database = database; }
  static async open(indexedDb = globalThis.indexedDB) {
    // A second open would queue behind the same request and receive no events.
    const pending = saveOpenings.get(indexedDb);
    if (pending) return pending;
    const opening = indexedDb.open(SAVE_DATABASE, SAVE_DATABASE_VERSION);
    opening.onupgradeneeded = event => {
      const database = opening.result;
      if (!database.objectStoreNames.contains('saves')) database.createObjectStore('saves', { keyPath: 'slot' });
      if (!database.objectStoreNames.contains('settings')) database.createObjectStore('settings');
      if (!database.objectStoreNames.contains('migrations')) database.createObjectStore('migrations', { keyPath: 'sourceSlot' });
      if (event.oldVersion === 1) {
        const store = opening.transaction.objectStore('saves');
        for (const [source, destination] of [['current', 'slot-1'], ['previous', 'slot-2']]) {
          const reading = store.get(source);
          reading.onsuccess = () => {
            if (reading.result) store.put({ ...reading.result, slot: destination });
            // Keep the original keys as immutable migration backups.
          };
        }
      }
    };
    const result = new Promise((resolve, reject) => {
      let blocked = false;
      opening.onblocked = () => {
        blocked = true;
        reject(new Error('存档数据库正在等待升级。请关闭其他打开游戏的页面后重试。'));
      };
      opening.onerror = () => {
        saveOpenings.delete(indexedDb);
        reject(opening.error ?? new Error('浏览器存储读取失败。'));
      };
      opening.onsuccess = () => {
        saveOpenings.delete(indexedDb);
        const db = opening.result;
        // IndexedDB keeps a blocked request queued after the caller gives up.
        if (blocked) { db.close(); return; }
        db.onversionchange = () => db.close();
        resolve(new SaveStorage(db));
      };
    });
    saveOpenings.set(indexedDb, result);
    return result;
  }
  async load(slot, contentId) {
    if (!SAVE_SLOTS.includes(slot) && !LEGACY_SLOTS.includes(slot) && !/^legacy-file-[0-9a-f]{64}$/.test(slot)) checkSlot(slot);
    const record = await request(this.database.transaction('saves').objectStore('saves').get(slot));
    return record ? validateSave(record, contentId) : null;
  }
  async list(contentId) {
    const transaction = this.database.transaction(['saves', 'migrations']);
    const store = transaction.objectStore('saves');
    const keys = [...SAVE_SLOTS, ...LEGACY_SLOTS];
    const [records, migrations] = await Promise.all([
      Promise.all(keys.map(slot => request(store.get(slot)))),
      request(transaction.objectStore('migrations').getAll()),
    ]);
    const summaries = await Promise.all(records.map(async (record, index) => {
      const summary = { slot: keys[index], occupied: !!record, valid: false, token: recordToken(record) };
      if (!record) return summary;
      try {
        await validateSave(record, contentId);
        const data = record.format === LEGACY_FORMAT ? JSON.parse(record.payload) : null;
        const migrated = migrations.some(m => (m.sourceSlot === keys[index] && m.sourceToken === recordToken(record) || m.originSlot === keys[index] && m.originToken === recordToken(record)));
        return { ...summary, valid: true, migrated, savedAt: record.savedAt,
          ...(record.summary ?? { name: data?.state?.player?.name ?? '', turn: data?.state?.turn ?? 0 }) };
      } catch (error) { return { ...summary, error: failure(error) }; }
    }));
    return { slots: summaries.slice(0, 8), legacyAutosave: summaries[8], legacy: summaries.slice(9) };
  }
  save(slot, payload, contentId, expected, summary, migration) {
    checkSlot(slot);
    nativeBytes(payload);
    if (typeof contentId !== 'string' || !contentId) return Promise.reject(new Error('资源版本无效。'));
    return this.#enqueue(async () => {
      const record = { format: SAVE_FORMAT, version: 1, slot, savedAt: new Date().toISOString(),
        contentId, payload, summary, checksum: await sha256(new TextEncoder().encode(payload)) };
      return this.#put(record, expected, migration);
    });
  }
  import(slot, record, contentId, expected) {
    checkSlot(slot);
    return this.#enqueue(async () => {
      await validateSave(record, contentId);
      if (record.format !== SAVE_FORMAT) throw new Error('旧网页存档须先恢复并转换，原件会保留。');
      return this.#put({ ...record, slot }, expected);
    });
  }
  async loadLegacy(slot, contentId) {
    if (!LEGACY_SLOTS.includes(slot)) throw new Error('旧存档槽无效。');
    const record = await this.load(slot, contentId);
    if (!record) throw new Error('旧存档已不存在。');
    const archived = await this.archiveLegacy(record, contentId);
    return { ...archived, originSlot: slot, originToken: recordToken(record) };
  }
  archiveLegacy(record, contentId) {
    return this.#enqueue(async () => {
      await validateSave(record, contentId);
      if (record.format !== LEGACY_FORMAT) throw new Error('迁移来源不是旧网页存档。');
      const archived = { ...record, slot: `legacy-file-${record.checksum}` };
      const transaction = this.database.transaction('saves', 'readwrite');
      const done = transactionDone(transaction);
      const store = transaction.objectStore('saves');
      const reading = store.get(archived.slot);
      let writeError;
      reading.onsuccess = () => {
        try { if (!reading.result) store.put(archived); }
        catch (error) { writeError = error; transaction.abort(); }
      };
      try { await done; } catch (error) {
        if (writeError?.name === 'QuotaExceededError') throw new Error('存储空间不足，无法建立迁移备份；旧存档已保留。');
        throw writeError ?? error;
      }
      const result = await this.load(archived.slot, contentId);
      return { ...result, sourceToken: recordToken(result) };
    });
  }
  #enqueue(action) {
    const writing = this.#writes.then(action);
    this.#writes = writing.catch(() => {});
    return writing;
  }
  async #put(record, expected, migration) {
    if (migration && (!(LEGACY_SLOTS.includes(migration.sourceSlot) || /^legacy-file-[0-9a-f]{64}$/.test(migration.sourceSlot)) || typeof migration.sourceToken !== 'string')) {
      throw new Error('迁移来源无效。');
    }
    if (migration?.originSlot !== undefined && (!LEGACY_SLOTS.includes(migration.originSlot) || typeof migration.originToken !== 'string')) throw new Error('迁移原槽无效。');
    const transaction = this.database.transaction(['saves', 'migrations'], 'readwrite');
    const done = transactionDone(transaction);
    const store = transaction.objectStore('saves');
    const latest = store.get(record.slot);
    const source = migration ? store.get(migration.sourceSlot) : null;
    let writeError, targetReady = false, sourceReady = !source;
    const commit = () => {
      if (!targetReady || !sourceReady) return;
      if (expected !== undefined && recordToken(latest.result) !== expected ||
          source && recordToken(source.result) !== migration.sourceToken) {
        writeError = new Error('存档已被其他页面修改，请刷新列表后重试。');
        transaction.abort(); return;
      }
      try {
        store.put(record);
        if (migration) transaction.objectStore('migrations').put({
          ...migration,
          backupSlot: migration.sourceSlot, backupToken: migration.sourceToken,
          sourceSlot: migration.originSlot ?? migration.sourceSlot,
          sourceToken: migration.originToken ?? migration.sourceToken,
          destination: record.slot, checksum: record.checksum, completedAt: record.savedAt,
        });
      } catch (error) { writeError = error; transaction.abort(); }
    };
    latest.onsuccess = () => { targetReady = true; commit(); };
    if (source) source.onsuccess = () => { sourceReady = true; commit(); };
    try { await done; return record; }
    catch (error) {
      const cause = writeError ?? error;
      if (cause?.name === 'QuotaExceededError') throw new Error('存储空间不足，旧存档已保留。请释放空间或导出备份。');
      throw cause;
    }
  }
  async settings() {
    const store = this.database.transaction('settings').objectStore('settings');
    const [keys, values] = await Promise.all([request(store.getAllKeys()), request(store.getAll())]);
    return Object.fromEntries(keys.map((key, index) => [String(key), values[index]]));
  }
  async setting(key, value) {
    if (typeof key !== 'string' || !key) throw new Error('设置名称无效。');
    if (value === undefined) return (await request(this.database.transaction('settings').objectStore('settings').get(key))) ?? null;
    const transaction = this.database.transaction('settings', 'readwrite');
    const done = transactionDone(transaction);
    transaction.objectStore('settings').put(value, key);
    await done;
    return value;
  }
}

/** Verified immutable bytes; every consumer receives its own copy. */
export class VerifiedAssets {
  #memory = new Map();
  #pending = new Map();
  #memoryBytes = 0;
  #cache;
  #writeCache = true;
  #reload = new Set();
  #queue = [];
  #warming = new Set();
  #foreground = 0;
  #timer;
  #abort = new AbortController();

  constructor(manifest, baseUrl, environment = globalThis) {
    this.environment = environment;
    this.baseUrl = baseUrl;
    this.manifest = manifest;
    this.objects = new Map(manifest.objects.map(object => [object.sha256, object]));
    this.byPath = new Map(manifest.objects.map(object => [object.path, object]));
  }

  object(reference) {
    let object;
    if (typeof reference === 'string') reference = { resourceId: reference };
    if (reference?.resourceId) object = this.objects.get(this.manifest.resources[reference.resourceId]?.sha256);
    else if (reference?.sha256) object = this.objects.get(reference.sha256);
    else if (reference?.path) object = this.byPath.get(reference.path);
    if (!object || !/^[0-9a-f]{64}$/.test(object.sha256) || !Number.isSafeInteger(object.bytes) || object.bytes < 1) {
      throw new Error(`资源目录中没有此对象：${reference?.resourceId ?? reference?.sha256 ?? reference?.path ?? ''}`);
    }
    const url = new URL(object.path, this.baseUrl);
    if (url.origin !== new URL(this.baseUrl).origin || !url.href.startsWith(this.baseUrl)) throw new Error('资源路径超出应用目录。');
    return object;
  }

  async bytes(reference) {
    this.#foreground++;
    try { return (await this.#read(this.object(reference), false)).slice(0); }
    finally { this.#foreground--; this.schedule(); }
  }

  prefetch(references) {
    const unique = new Map();
    for (const reference of references) {
      const object = this.object(reference);
      if (!this.#memory.has(object.sha256) && !this.#warming.has(object.sha256)) unique.set(object.sha256, object);
    }
    this.#queue = [...unique.values()];
    this.schedule();
  }

  schedule() {
    if (this.#abort.signal.aborted || this.#timer || !this.#queue.length) return;
    this.#timer = this.environment.setTimeout(() => {
      this.#timer = undefined;
      const environment = this.environment;
      const connection = environment.navigator?.connection;
      if (this.#foreground || environment.document?.hidden || environment.navigator?.onLine === false ||
          connection?.saveData || ['slow-2g', '2g'].includes(connection?.effectiveType)) return;
      while (this.#warming.size < 2 && this.#queue.length) {
        const object = this.#queue.shift();
        this.#warming.add(object.sha256);
        void this.#read(object, true).catch(() => {}).finally(() => {
          this.#warming.delete(object.sha256); this.schedule();
        });
      }
    }, 64);
  }

  async #storage() {
    return this.#cache ??= Promise.resolve().then(() => this.environment.caches?.open(OBJECT_CACHE)).catch(() => undefined);
  }

  async #valid(bytes, object) {
    return bytes.byteLength === object.bytes && await sha256(bytes, this.environment.crypto) === object.sha256;
  }

  #read(object, background) {
    if (this.#abort.signal.aborted) return Promise.reject(new Error("资源读取已取消。"));
    const cached = this.#memory.get(object.sha256);
    if (cached) {
      this.#memory.delete(object.sha256); this.#memory.set(object.sha256, cached);
      return Promise.resolve(cached);
    }
    if (this.#pending.has(object.sha256)) return this.#pending.get(object.sha256);
    const loading = this.#load(object, background).then(bytes => {
      if (!this.#abort.signal.aborted && bytes.byteLength <= MEMORY_LIMIT) {
        while (this.#memoryBytes + bytes.byteLength > MEMORY_LIMIT) {
          const oldest = this.#memory.keys().next().value;
          this.#memoryBytes -= this.#memory.get(oldest).byteLength; this.#memory.delete(oldest);
        }
        this.#memory.set(object.sha256, bytes); this.#memoryBytes += bytes.byteLength;
      }
      return bytes;
    }).finally(() => this.#pending.delete(object.sha256));
    this.#pending.set(object.sha256, loading);
    return loading;
  }

  async #load(object, background) {
    const url = new URL(object.path, this.baseUrl).href;
    const cache = await this.#storage();
    let reload = this.#reload.has(object.sha256);
    try {
      const cached = await cache?.match(url, { ignoreVary: true });
      if (cached) {
        const bytes = await cached.arrayBuffer();
        if (await this.#valid(bytes, object)) return bytes;
        reload = true; this.#reload.add(object.sha256);
        await cache.delete(url, { ignoreVary: true });
      }
    } catch { reload = true; }
    const response = await this.environment.fetch(url, {
      cache: reload ? 'reload' : 'default', priority: background ? 'low' : 'high',
      signal: AbortSignal.any([this.#abort.signal, AbortSignal.timeout(120_000)]),
    });
    if (!response.ok) throw new Error(`资源读取失败（${response.status}）。`);
    const bytes = await response.arrayBuffer();
    if (!await this.#valid(bytes, object)) {
      this.#reload.add(object.sha256); throw new Error('资源长度或 SHA-256 校验失败，请重新加载。');
    }
    this.#reload.delete(object.sha256);
    if (cache && this.#writeCache) {
      try { await cache.put(url, new Response(bytes, { headers: { 'Content-Type': response.headers.get('Content-Type') ?? 'application/octet-stream' } })); }
      catch { this.#writeCache = false; }
    }
    return bytes;
  }

  dispose() { this.#abort.abort(); this.#writeCache=false; this.environment.clearTimeout(this.#timer); this.#queue = []; }
}

// seeked can precede the decoder's new drawable frame. Match the compositor
// timestamp before copying pixels, including the first loaded frame.
export function waitForVideoFrame(video, { frame, fps, event, action, signal }, environment = globalThis) {
  return new Promise((resolve, reject) => {
    const page = video.ownerDocument;
    const hasFrameCallback = typeof video.requestVideoFrameCallback === 'function';
    let timeout, callback = null, animation = null, ready = false, presented = false, settled = false;
    const finish = error => {
      if (settled) return;
      settled = true;
      environment.clearTimeout(timeout);
      if (callback !== null) video.cancelVideoFrameCallback(callback);
      if (animation !== null) environment.cancelAnimationFrame(animation);
      video.removeEventListener(event, loaded); video.removeEventListener('error', failed);
      signal?.removeEventListener('abort', cancelled);
      page?.removeEventListener('visibilitychange', restartTimeout);
      if (error) reject(error); else resolve();
    };
    const complete = () => { if (ready && presented) finish(); };
    const restartTimeout = () => {
      environment.clearTimeout(timeout);
      // Background documents stop RVFC/RAF. Resume the timeout with rendering.
      if (!page?.hidden) timeout = environment.setTimeout(() => finish(new Error('影片解码超时，请重试。')), 30_000);
    };
    const cancelled = () => finish(new Error('影片请求已取消。'));
    const failed = () => finish(new Error(`影片解码失败：${video.error?.message ?? event}`));
    const loaded = () => {
      ready = true;
      if (hasFrameCallback) complete();
      else animation = environment.requestAnimationFrame(() => {
        animation = environment.requestAnimationFrame(() => { animation = null; presented = true; complete(); });
      });
    };
    const presentedFrame = (_now, metadata) => {
      callback = null;
      // WebM PTS is quantized to milliseconds; rounding identifies the frame.
      if (Math.round(metadata.mediaTime * fps) === frame) { presented = true; complete(); }
      else callback = video.requestVideoFrameCallback(presentedFrame);
    };
    if (signal?.aborted) { cancelled(); return; }
    video.addEventListener(event, loaded, { once: true });
    video.addEventListener('error', failed, { once: true });
    signal?.addEventListener('abort', cancelled, { once: true });
    page?.addEventListener('visibilitychange', restartTimeout);
    restartTimeout();
    if (hasFrameCallback) callback = video.requestVideoFrameCallback(presentedFrame);
    try { action?.(); } catch (error) { finish(error); }
  });
}

class VideoFrames {
  #videos = new Map();
  #generation = 0;
  #abort = new AbortController();
  constructor(assets) { this.assets = assets; }
  async frame({ resourceId, milliseconds = 0, frame, fps = 24, generation = 0 }) {
    if (!Number.isFinite(fps) || fps <= 0 || !Number.isFinite(milliseconds) || milliseconds < 0) throw new Error('影片时间无效。');
    const requestedFrame = frame ?? Math.floor(milliseconds * fps / 1000);
    if (!Number.isSafeInteger(requestedFrame) || requestedFrame < 0) throw new Error('影片帧序号无效。');
    const localGeneration = this.#generation;
    const signal = this.#abort.signal;
    const media = this.assets.object({ resourceId }).media;
    const frameCount = media?.frames;
    if (!Number.isSafeInteger(frameCount) || frameCount < 1) throw new Error('影片帧数无效。');
    const slot = Math.min(requestedFrame, frameCount - 1);
    // The WebM preserves the source AVI's gaps in decoded timestamps.
    // Hold the preceding encoded image in those slots.
    const emptyRange = media.emptyFrameRanges?.find(([first, last]) => first <= slot && slot <= last);
    const targetFrame = emptyRange ? emptyRange[0] - 1 : slot;
    let loading = this.#videos.get(resourceId);
    if (!loading) {
      loading = this.assets.bytes({ resourceId }).then(async bytes => {
        const video = document.createElement('video');
        video.muted = true; video.playsInline = true; video.preload = 'auto'; video.disablePictureInPicture = true;
        const url = URL.createObjectURL(new Blob([bytes], { type: 'video/webm' }));
        try { await waitForVideoFrame(video, { frame: 0, fps, event: 'loadeddata', signal, action: () => { video.src = url; video.load(); } }); }
        catch (error) { video.removeAttribute('src'); video.load(); URL.revokeObjectURL(url); throw error; }
        return { video, url, chain: Promise.resolve(), canvas: document.createElement('canvas'), decodedFrame: 0 };
      });
      this.#videos.set(resourceId, loading);
      void loading.catch(() => { if (this.#videos.get(resourceId) === loading) this.#videos.delete(resourceId); });
    }
    const item = await loading;
    const operation = item.chain.then(async () => {
      if (localGeneration !== this.#generation) throw new Error('影片请求已取消。');
      const { video, canvas } = item;
      if (item.decodedFrame !== targetFrame) {
        // A failed seek may still move the decoder. Do not reuse its old frame.
        item.decodedFrame = -1;
        // The verified frame count avoids duration rounding at the last frame.
        // Seek inside the frame so a quantized PTS cannot select its predecessor.
        const time = (targetFrame + .25) / fps;
        await waitForVideoFrame(video, { frame: targetFrame, fps, event: 'seeked', signal, action: () => { video.currentTime = time; } });
        item.decodedFrame = targetFrame;
      }
      if (localGeneration !== this.#generation) throw new Error('影片请求已取消。');
      canvas.width = video.videoWidth; canvas.height = video.videoHeight;
      const context = canvas.getContext('2d', { willReadFrequently: true });
      if (!context) throw new Error('浏览器无法读取影片帧。');
      context.drawImage(video, 0, 0);
      const pixels = context.getImageData(0, 0, canvas.width, canvas.height).data;
      return { value: { resourceId, frame: requestedFrame, fps, generation, width: canvas.width, height: canvas.height }, bytes: new Uint8Array(pixels.buffer) };
    });
    item.chain = operation.catch(() => {});
    return operation;
  }
  close() {
    this.#generation++;
    this.#abort.abort(); this.#abort = new AbortController();
    for (const loading of this.#videos.values()) void loading.then(({ video, url }) => {
      video.pause(); video.removeAttribute('src'); video.load(); URL.revokeObjectURL(url);
    }).catch(() => {});
    this.#videos.clear();
  }
}

function chooseSave() {
  return new Promise((resolve, reject) => {
    const input = document.createElement('input');
    input.type = 'file'; input.accept = '.n2,.json,.vlsave'; input.hidden = true;
    const finish = file => { input.remove(); if (file) resolve(file); else reject(new Error('已取消选择存档。')); };
    input.addEventListener('change', () => finish(input.files?.[0]), { once: true });
    input.addEventListener('cancel', () => finish(), { once: true });
    document.body.append(input); input.click();
  });
}

export function downloadSave(record) {
  const native = record.format === SAVE_FORMAT;
  const bytes = native ? nativeBytes(record.payload) : JSON.stringify(record);
  const url = URL.createObjectURL(new Blob([bytes], { type: native ? 'application/octet-stream' : 'application/json' }));
  const anchor = document.createElement('a'); anchor.href = url;
  anchor.download = native ? `save${record.slot?.replace('native-', '') ?? 0}.n2` : `虚拟人生-旧档备份-${record.slot}.vlsave.json`;
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}

// Test-build inspection is read-only. Keep the original JSON for exact copies;
// unsafe integer tokens become BigInt so ordinary JSON.stringify cannot
// silently round a sentinel before a test reimports an isolated presentation.
export function testInspectionView(payload) {
  if (typeof payload.presentationJson !== 'string') throw new Error('测试检查缺少原始表现状态。');
  const presentation = JSON.parse(payload.presentationJson, (_key, value, context) => {
    if (typeof value === 'number' && Number.isInteger(value) && !Number.isSafeInteger(value)) {
      if (!context?.source) throw new Error('浏览器不支持无损测试状态检查。');
      if (/^-?\d+$/.test(context.source)) return BigInt(context.source);
    }
    return value;
  });
  const freeze = value => {
    if (value && typeof value === 'object') { Object.values(value).forEach(freeze); Object.freeze(value); }
    return value;
  };
  return Object.freeze({ ...payload, audio: freeze(payload.audio), audioStops: freeze(payload.audioStops), presentation: freeze(presentation) });
}

export function createPlatform(callback) {
  let storage;
  let assets;
  let videos;
  let baseUrl = new URL('./', document.baseURI).href;
  let ime;
  let imeGeneration = 0;
  let audioUnlocked = false;
  let diagnostics = Object.freeze({ loading: true });
  let testApi = false;
  let inspectId = 1;
  const inspections = new Map();
  let disposed = false;
  const cleanups = [];
  const emit = (id, operation, value = null, bytes = new Uint8Array(), error = null) => {
    if (!disposed) callback({ id, operation, value, bytes, error });
  };
  const listen = (target, type, listener) => {
    target?.addEventListener(type, listener); cleanups.push(() => target?.removeEventListener(type, listener));
  };
  const publishDiagnostics = () => {
    const api = { get diagnostics() { return diagnostics; } };
    if (testApi) api.inspect = () => new Promise((resolve, reject) => {
      const id = inspectId++;
      const timeout = setTimeout(() => { inspections.delete(id); reject(new Error('只读测试检查超时。')); }, 15_000);
      inspections.set(id, value => { clearTimeout(timeout); resolve(value); });
      emit(0, 'testInspect', { id });
    });
    if (testApi) api.input = value => {
      if (!value || typeof value !== 'object') throw new Error('测试输入无效。');
      const input = {};
      if (typeof value.controlId === 'string') input.controlId = value.controlId;
      else if (typeof value.key === 'string') {
        input.key = value.key;
        if (typeof value.down === 'boolean') input.down = value.down;
      } else if (Number.isFinite(value.frameMs) && value.frameMs >= 0) input.frameMs = value.frameMs;
      else throw new Error('测试只允许控件、按键或时间输入。');
      emit(0, 'testInput', input);
    };
    Object.defineProperty(window, '__virtualLifeBevy', { configurable: true, value: Object.freeze(api) });
  };
  publishDiagnostics();
  const viewportCanvas = document.querySelector('#game-canvas');
  const ariaStatus = document.querySelector('#platform-status');
  const loadingStatus = document.querySelector('#loading-status');
  const mobileControls = document.querySelector('#mobile-controls');
  let loadingTimer;
  let controlSignature = '';
  let shortcutsLoading = false;
  const updatePlayerUi = payload => {
    if (loadingStatus) {
      if (!payload.loading || payload.error || viewportCanvas?.dataset.ready !== 'true') {
        clearTimeout(loadingTimer);
        loadingTimer = undefined;
        loadingStatus.hidden = true;
      } else if (loadingStatus.hidden && loadingTimer === undefined) {
        loadingTimer = setTimeout(() => { loadingTimer = undefined; loadingStatus.hidden = false; }, 300);
      }
    }
    if (!mobileControls) return;
    if (payload.loading && !payload.error) {
      if (!shortcutsLoading) {
        shortcutsLoading = true;
        for (const button of mobileControls.children) {
          button.setAttribute('aria-disabled', 'true');
          button.tabIndex = -1;
        }
      }
      return;
    }
    const controls = payload.error ? [] :
      (payload.controls ?? []).filter(control => control.enabled && control.browser_control);
    const signature = JSON.stringify(controls.map(({ id, label }) => [id, label]));
    if (shortcutsLoading || signature !== controlSignature) {
      // Replace buttons across loading boundaries so a press cannot carry into a new scene.
      shortcutsLoading = false;
      controlSignature = signature;
      const focusedId = mobileControls.contains(document.activeElement) ? document.activeElement.dataset.controlId : null;
      const buttons = controls.map(control => {
        const button = document.createElement('button');
        button.type = 'button'; button.dataset.controlId = control.id;
        button.textContent = control.label;
        return button;
      });
      mobileControls.replaceChildren(...buttons);
      mobileControls.hidden = buttons.length === 0;
      if (focusedId) (buttons.find(button => button.dataset.controlId === focusedId) ?? viewportCanvas)?.focus();
    }
  };
  listen(mobileControls, 'click', event => {
    const id = event.target.closest('button')?.dataset.controlId;
    if (!id || diagnostics.loading || diagnostics.error) return;
    emit(0, 'webControl', { id, generation: diagnostics.generation });
  });
  cleanups.push(() => clearTimeout(loadingTimer));
  let marginPointer = null;
  const updateMarginPointer = point => {
    if (marginPointer?.[0] === point?.[0] && marginPointer?.[1] === point?.[1]) return;
    marginPointer = point;
    emit(0, 'marginPointer', point);
  };
  const closeIme = () => {
    if (!ime) return;
    const editor = ime;
    const wasFocused = document.activeElement === editor;
    ime = undefined;
    editor.remove();
    if (wasFocused) viewportCanvas?.focus();
  };
  const viewportSize = () => {
    updateMarginPointer(null);
    const bounds = viewportCanvas?.getBoundingClientRect();
    if (bounds?.width > 0 && bounds.height > 0) emit(0, 'viewportSize', { width: bounds.width, height: bounds.height });
  };
  if (viewportCanvas) {
    const observer = new ResizeObserver(viewportSize);
    observer.observe(viewportCanvas);
    cleanups.push(() => observer.disconnect());
    listen(window, 'resize', viewportSize);
    // Native relative mouse navigation and cursors follow motion into the page margins.
    // The canvas still owns button events and hit testing.
    listen(window, 'pointermove', event => {
      if (event.pointerType !== 'mouse') return;
      const { left, right, top, bottom } = viewportCanvas.getBoundingClientRect();
      const outside = event.clientX < left || event.clientX >= right
        || event.clientY < top || event.clientY >= bottom;
      updateMarginPointer(outside ? [event.clientX - left, event.clientY - top] : null);
    });
    listen(window, 'pointerout', event => {
      if (event.pointerType === 'mouse' && event.relatedTarget === null) updateMarginPointer(null);
    });
    listen(window, 'blur', () => updateMarginPointer(null));
    viewportSize();
  }
  const visibility = () => {
    emit(0, 'visibility', { hidden: document.hidden, online: navigator.onLine }); assets?.schedule();
  };
  listen(document, 'visibilitychange', visibility);
  listen(window, 'online', visibility); listen(window, 'offline', visibility);
  listen(navigator.connection, 'change', () => assets?.schedule());
  const unlockAudio = async () => {
    const contexts = [...(globalThis[AUDIO_CONTEXTS] ?? [])];
    await Promise.all(contexts.filter(context => context.state === 'suspended').map(context => context.resume()));
    const state = contexts.length && contexts.every(context => context.state === 'running') ? 'running' : 'suspended';
    if (!audioUnlocked || state !== 'running') emit(0, 'audioUnlocked', { state, audioDeviceAvailable: audioDeviceAvailable() });
    audioUnlocked = state === 'running';
    return { state, audioDeviceAvailable: audioDeviceAvailable() };
  };
  const gestureUnlock = () => {
    // A previously unlocked context may suspend again (or a new Bevy context
    // may appear). Check the live contexts on every real gesture.
    void unlockAudio().catch(error => emit(0, 'audioUnlocked', null, undefined, failure(error)));
  };
  listen(document, 'pointerdown', gestureUnlock); listen(document, 'keydown', gestureUnlock);

  const operations = {
    async init(payload) {
      testApi = payload.testApi === true && ['localhost', '127.0.0.1', '[::1]'].includes(location.hostname);
      publishDiagnostics();
      if (payload.baseUrl) baseUrl = new URL(payload.baseUrl, document.baseURI).href;
      const paths = ['manifest.json', 'catalog/maps.json', 'catalog/rules.json', 'catalog/events.json', 'catalog/questionnaires.json', 'catalog/glyphs.json', 'catalog/native-ui.json', 'catalog/native-housing.json', 'catalog/native-fortune.json', 'catalog/native-school.json', 'catalog/native-allocation.json', 'catalog/native-profile.json'];
      const catalogs = await Promise.all(paths.map(async path => {
        const response = await fetch(new URL(`assets/${path}`, baseUrl));
        if (!response.ok) throw new Error(`资源目录读取失败（${response.status}）：${path}`);
        return response.json();
      }));
      const [manifest, maps, rules, events, questionnaires, glyphs, nativeUi, nativeHousing, nativeFortune, nativeSchool, nativeAllocation, nativeProfile] = catalogs;
      // One lookup table serves all Bevy scene composition; never scan 5,000
      // manifest objects for every sprite on every frame.
      manifest._objects = Object.fromEntries(manifest.objects.map(object => [object.sha256, object]));
      manifest._nativeUi = nativeUi; manifest._nativeHousing = nativeHousing; manifest._nativeFortune = nativeFortune;
      manifest._nativeSchool = nativeSchool;manifest._nativeAllocation = nativeAllocation;
      manifest._nativeProfile = nativeProfile;
      if (manifest.formatVersion !== 1 || !Array.isArray(manifest.objects) || maps.formatVersion !== 1) throw new Error('不支持的资源目录。');
      assets?.dispose(); videos?.close(); assets = new VerifiedAssets(manifest, baseUrl); videos = new VideoFrames(assets);
      let settings = {}, storageError = null;
      try { storage ??= await SaveStorage.open(); settings = await storage.settings(); }
      catch (error) { storageError = failure(error); }
      return { manifest, maps, rules, events, questionnaires, glyphs, settings, storageError, baseUrl, seed: Math.floor(Date.now() / 1000) >>> 0, audioDeviceAvailable: audioDeviceAvailable() };
    },
    async testInspection(payload) {
      if (testApi) { inspections.get(payload.id)?.(testInspectionView(payload)); inspections.delete(payload.id); }
      return null;
    },
    async scene(payload) {
      // Browser controls only project currently enabled Bevy controls.
      diagnostics = Object.freeze(structuredClone(payload));
      const canvas = document.querySelector('canvas');
      if (canvas) {
        if (payload.loading === false && !payload.error) canvas.dataset.ready = 'true';
        if (payload.error && canvas.dataset.ready !== 'true') {
          window.dispatchEvent(new CustomEvent('virtual-life-startup-error', { detail: payload.error }));
        }
        canvas.setAttribute('aria-label', payload.description || '虚拟人生');
        canvas.setAttribute('aria-busy', String(!!payload.loading));
        canvas.setAttribute('aria-description', (payload.controls ?? []).filter(control => control.enabled).map(control => control.label).join('，'));
      }
      updatePlayerUi(payload);
      const announcement = payload.error || (!payload.loading && (payload.notice || payload.description)) || '';
      if (ariaStatus && ariaStatus.textContent !== announcement) {
        ariaStatus.textContent = announcement;
      }
      return null;
    },
    async asset(payload) {
      if (!assets) throw new Error('资源目录尚未初始化。');
      const object = assets.object(payload);
      return { value: { resourceId: payload.resourceId ?? null, generation: payload.generation, ...object }, bytes: new Uint8Array(await assets.bytes(payload)) };
    },
    async prefetch(payload) {
      if (!assets) throw new Error('资源目录尚未初始化。');
      assets.prefetch(payload.resources ?? payload.resourceIds ?? []); return null;
    },
    async save(payload) { storage ??= await SaveStorage.open(); return storage.save(payload.slot, payload.payload, payload.contentId, payload.expected, payload.summary, payload.migration); },
    async migrate(payload) { storage ??= await SaveStorage.open(); return storage.save(payload.slot, payload.payload, payload.contentId, payload.expected, payload.summary, payload.migration); },
    async loadLegacy(payload) { storage ??= await SaveStorage.open(); return storage.loadLegacy(payload.slot, payload.contentId); },
    async archiveLegacy(payload) { storage ??= await SaveStorage.open(); return storage.archiveLegacy(payload.record, payload.contentId); },
    async listSaves(payload) { storage ??= await SaveStorage.open(); return storage.list(payload.contentId); },
    async commitImport(payload) { storage ??= await SaveStorage.open(); return storage.import(payload.slot, payload.record, payload.contentId, payload.expected); },
    async load(payload) { storage ??= await SaveStorage.open(); return storage.load(payload.slot, payload.contentId); },
    async settingsGet(payload) { storage ??= await SaveStorage.open(); return payload.key ? storage.setting(payload.key) : storage.settings(); },
    async settingsSet(payload) { storage ??= await SaveStorage.open(); return storage.setting(payload.key, payload.value); },
    async import(payload) {
      checkSlot(payload.slot);
      const file = await chooseSave();
      if (file.size > 8 * 1024 * 1024) throw new Error('存档文件超过 8 MiB 限制。');
      if (/\.n2$/i.test(file.name)) {
        if (file.size !== 7980) throw new Error('原版存档必须为 7980 字节。');
        const bytes = new Uint8Array(await file.arrayBuffer());
        const data = Array.from(bytes, b => b.toString(16).padStart(2, '0')).join('');
        return { format: SAVE_FORMAT, version: 1, payload: data, contentId: payload.contentId,
          savedAt: new Date(file.lastModified || Date.now()).toISOString(), checksum: await sha256(new TextEncoder().encode(data)) };
      }
      return validateSave(JSON.parse(await file.text()), payload.contentId);
    },
    async export(payload) {
      storage ??= await SaveStorage.open();
      const record = await storage.load(payload.slot, payload.contentId);
      if (!record) throw new Error('还没有可以导出的存档。');
      return record;
    },
    async download(payload) { await validateSave(payload.record, payload.contentId); downloadSave(payload.record); return null; },
    async ime(payload) {
      imeGeneration = payload.generation ?? imeGeneration + 1;
      if (payload.active === false) { closeIme(); return null; }
      if (!ime) {
        const editor = document.createElement('textarea');
        ime = editor;
        let composing = false;
        const publishText = () => {
          if (ime === editor && !composing) emit(0, 'ime', { text: editor.value, generation: imeGeneration, composing: false });
        };
        editor.setAttribute('aria-label', payload.label ?? '角色姓名');
        Object.assign(editor.style, { position: 'fixed', left: '0', bottom: '0', width: '1px', height: '1px', opacity: '0.01', zIndex: '-1' });
        editor.tabIndex = -1;
        editor.autocomplete = 'off'; editor.spellcheck = false;
        editor.addEventListener('compositionstart', () => { composing = true; });
        editor.addEventListener('compositionend', () => { composing = false; publishText(); });
        editor.addEventListener('input', publishText);
        editor.addEventListener('keydown', event => {
          if (ime !== editor || !['Enter', 'Escape'].includes(event.key)) return;
          event.stopPropagation();
          if (composing || event.isComposing) return;
          event.preventDefault();
          emit(0, 'ime', { text: editor.value, generation: imeGeneration, composing: false, action: event.key === 'Escape' ? 'cancel' : 'confirm', active: false });
          closeIme();
        });
        document.body.append(editor);
      }
      ime.value = payload.text ?? ''; ime.maxLength = payload.maxLength ?? 64; ime.focus();
      return { generation: imeGeneration };
    },
    async fullscreen() {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await document.documentElement.requestFullscreen();
      return { active: !!document.fullscreenElement };
    },
    async exit() {
      assets?.dispose(); videos?.close(); closeIme();
      for (const context of globalThis[AUDIO_CONTEXTS] ?? []) {
        if (context.state !== 'closed') await context.close().catch(() => {});
      }
      window.close();
      // Browsers may reject close() for a user-opened tab. Keep a static exit page.
      const main = document.createElement('main');
      main.id = 'game-exited'; main.style.cssText = 'position:fixed;inset:0;display:grid;place-content:center;gap:1rem;text-align:center;background:#111;color:#fff;font:20px sans-serif';
      const title = document.createElement('p'); title.textContent = '游戏已退出';
      const restart = document.createElement('a'); restart.href = location.href; restart.textContent = '重新进入'; restart.style.color = '#cce5ff';
      main.append(title, restart); document.body.replaceChildren(main);
      disposed = true; for (const cleanup of cleanups) cleanup(); delete window.__virtualLifeBevy;
      return null;
    },
    async manual() { window.open(new URL('manual/index.htm', baseUrl).href, '_blank', 'noopener'); return null; },
    async videoFrame(payload) { if (!videos) throw new Error('资源目录尚未初始化。'); return videos.frame(payload); },
    async videoClose() { videos?.close(); return null; },
    async audioUnlock() { return unlockAudio(); },
    async fatal(payload) { window.dispatchEvent(new CustomEvent('virtual-life-fatal', { detail: payload.message })); return null; },
    async checksum(payload) { return { checksum: await sha256(new TextEncoder().encode(payload.text)) }; },
  };
  return {
    request(id, operation, payload) {
      const action = operations[operation];
      if (!action) { emit(id, operation, null, undefined, `未知浏览器操作：${operation}`); return; }
      // Start immediately so file pickers/fullscreen can retain user activation.
      let result;
      try { result = action(payload ?? {}); }
      catch (error) { emit(id, operation, null, undefined, failure(error)); return; }
      void Promise.resolve(result).then(result => {
        if (result?.bytes instanceof Uint8Array) emit(id, operation, result.value, result.bytes);
        else emit(id, operation, result);
      }).catch(error => emit(id, operation, ['asset', 'videoFrame'].includes(operation) ? { resourceId: payload.resourceId, generation: payload.generation } : null, undefined, failure(error)));
    },
    dispose() {
      disposed = true; for (const cleanup of cleanups) cleanup(); assets?.dispose(); videos?.close();
      closeIme(); delete window.__virtualLifeBevy;
    },
  };
}
