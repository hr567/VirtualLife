// IndexedDB transactions, versioned reads and file envelopes. The domain validates native bytes.
const SAVE_DATABASE = 'virtual-life-bevy';
const LEGACY_FORMAT = 'virtual-life-bevy-save';
export const SAVE_FORMAT = 'virtual-life-native-save';
export const LEGACY_CONTENT_IDS = Object.freeze(['714096cc73b463bffcfcae9a45f3166c5197068b3df432bc1bd8e8ecc3875e22']);
export const SAVE_DATABASE_VERSION = 3;
export const SAVE_SLOTS = Object.freeze(Array.from({ length: 8 }, (_, index) => `native-${index}`));
export const LEGACY_SLOTS = Object.freeze(Array.from({ length: 9 }, (_, index) => `slot-${index}`));
export const checkSlot = slot => { if (!SAVE_SLOTS.includes(slot)) throw new Error('无效的原版存档槽。'); };
const recordToken = record => record ? JSON.stringify(record) : null;
const saveOpenings = new WeakMap();

const request = operation => new Promise((resolve, reject) => {
  operation.onsuccess = () => resolve(operation.result);
  operation.onerror = () => reject(operation.error ?? new Error('浏览器存储读取失败。'));
});
/** @returns {Promise<void>} */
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
  constructor(database) { this.database = database; this.closed = false; }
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
        const storage = new SaveStorage(db);
        db.onversionchange = () => { storage.closed = true; db.close(); };
        db.onclose = () => { storage.closed = true; };
        resolve(storage);
      };
    });
    saveOpenings.set(indexedDb, result);
    return result;
  }
  async load(slot, contentId, expected) {
    if (!SAVE_SLOTS.includes(slot) && !LEGACY_SLOTS.includes(slot) && !/^legacy-file-[0-9a-f]{64}$/.test(slot)) checkSlot(slot);
    const record = await request(this.database.transaction('saves').objectStore('saves').get(slot));
    // Compare and consume the same IndexedDB snapshot. Never re-read after confirmation.
    if (expected !== undefined && recordToken(record) !== expected) {
      throw new Error('存档已被其他页面修改，请刷新列表后重试。');
    }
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
      } catch (error) { return { ...summary, error: error instanceof Error ? error.message : String(error) }; }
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
  async loadLegacy(slot, contentId, expected) {
    if (!LEGACY_SLOTS.includes(slot)) throw new Error('旧存档槽无效。');
    const record = await this.load(slot, contentId, expected);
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
  /** @template T @param {() => Promise<T>} action @returns {Promise<T>} */
  #enqueue(action) {
    const writing = this.#writes.then(action);
    this.#writes = writing.then(() => {}, () => {});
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

export function downloadSave(record) {
  const native = record.format === SAVE_FORMAT;
  const bytes = native ? nativeBytes(record.payload) : JSON.stringify(record);
  const url = URL.createObjectURL(new Blob([bytes], { type: native ? 'application/octet-stream' : 'application/json' }));
  const anchor = document.createElement('a'); anchor.href = url;
  anchor.download = native ? `save${record.slot?.replace('native-', '') ?? 0}.n2` : `虚拟人生-旧档备份-${record.slot}.vlsave.json`;
  anchor.click();
  setTimeout(() => URL.revokeObjectURL(url), 10_000);
}
