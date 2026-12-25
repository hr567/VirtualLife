import { sha256 } from './storage.js';
const OBJECT_CACHE = 'virtual-life-disc-v1';
const MEMORY_LIMIT = 32 * 1024 * 1024;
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
    try {
      const object = this.object(reference);
      const warming = this.#warming.has(object.sha256) && this.#pending.has(object.sha256);
      try { return (await this.#read(object, false)).slice(0); }
      catch (error) {
        // A failed prediction must still allow the first foreground read.
        if (!warming || this.#abort.signal.aborted) throw error;
        return (await this.#read(object, false)).slice(0);
      }
    }
    finally { this.#foreground--; this.schedule(); }
  }

  #touch(hash) {
    const bytes = this.#memory.get(hash);
    if (!bytes) return;
    this.#memory.delete(hash); this.#memory.set(hash, bytes);
    return bytes;
  }

  cachedBytes(resourceId) {
    if (this.#abort.signal.aborted) return;
    const bytes = this.#touch(this.manifest.resources[resourceId]?.sha256);
    if (bytes) return new Uint8Array(bytes.slice(0));
  }

  prefetch(references) {
    // Reserve space in plan order, including hits. Otherwise the speculative
    // tail (other maps and minigames) evicts the very next scene before entry.
    const seen = new Set();
    let remaining = MEMORY_LIMIT;
    this.#queue = [];
    for (const reference of references) {
      if (remaining === 0) break;
      const object = this.object(reference);
      if (seen.has(object.sha256)) continue;
      seen.add(object.sha256);
      // A large movie goes straight to persistent storage without entering the LRU.
      if (object.bytes <= MEMORY_LIMIT) {
        if (object.bytes > remaining) continue;
        remaining -= object.bytes;
      }
      if (!this.#touch(object.sha256) && !this.#warming.has(object.sha256)) this.#queue.push(object);
    }
    this.schedule();
  }

  schedule(delay = 64) {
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
          this.#warming.delete(object.sha256); this.schedule(0);
        });
      }
    }, delay);
  }

  async #storage() {
    return this.#cache ??= Promise.resolve().then(() => this.environment.caches?.open(OBJECT_CACHE)).catch(() => undefined);
  }

  async #valid(bytes, object) {
    return bytes.byteLength === object.bytes && await sha256(bytes, this.environment.crypto) === object.sha256;
  }

  #read(object, background) {
    if (this.#abort.signal.aborted) return Promise.reject(new Error("资源读取已取消。"));
    const cached = this.#touch(object.sha256);
    if (cached) return Promise.resolve(cached);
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
