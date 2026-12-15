/** Browser services for the Bevy client. No game rules or visible game rendering live here. */
import { SaveStorage, SAVE_FORMAT, checkSlot, downloadSave, sha256, validateSave } from '#storage';
import { VerifiedAssets } from '#assets';
export { SaveStorage, downloadSave, sha256, validateSave, SAVE_SLOTS, LEGACY_SLOTS,
  LEGACY_CONTENT_IDS, SAVE_DATABASE_VERSION, nativeBytes } from '#storage';
export { VerifiedAssets } from '#assets';
const AUDIO_CONTEXTS = Symbol.for('virtual-life-bevy.audio-contexts');
const audioDeviceAvailable = () => [...(globalThis[AUDIO_CONTEXTS] ?? [])].some(context => context.state !== 'closed');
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
      if (error) reject(error); else resolve(undefined);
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

// Test-build inspection is read-only. Keep the original JSON for exact copies;
// unsafe integer tokens become BigInt so ordinary JSON.stringify cannot
// silently round a sentinel before a test reimports an isolated presentation.
export function testInspectionView(payload) {
  if (typeof payload.presentationJson !== 'string') throw new Error('测试检查缺少原始表现状态。');
  const presentation = JSON.parse(payload.presentationJson, (_key, value, context = undefined) => {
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
  const getStorage = async () => {
    if (!storage || storage.closed) storage = await SaveStorage.open();
    return storage;
  };
  function storageWarning(message) {
    const warning = /** @type {HTMLElement} */ (document.querySelector('#storage-status'));
    if (!warning) return;
    warning.hidden = !message;
    warning.textContent = message ? '本地存档暂不可用，请在存档页重试。' : '';
  }
  let assets;
  let videos;
  let baseUrl = new URL('./', document.baseURI).href;
  let ime;
  let imeGeneration = 0;
  let audioUnlocked = false;
  /** @type {Readonly<{loading:boolean, error?:string, volume?:number, generation?:number}>} */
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
    if (testApi) api.reviewScene = (scene,style,bytes) => emit(0,'reviewScene',{scene,style},bytes);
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
  const viewportCanvas = /** @type {HTMLCanvasElement} */ (document.querySelector('#game-canvas'));
  const ariaStatus = /** @type {HTMLElement} */ (document.querySelector('#platform-status'));
  const loadingStatus = /** @type {HTMLElement} */ (document.querySelector('#loading-status'));
  const mobileControls = /** @type {HTMLElement} */ (document.querySelector('#mobile-controls'));
  const volume = /** @type {HTMLInputElement} */ (document.querySelector('#volume-slider'));
  listen(volume, 'input', () => {
    if (!diagnostics.loading && !diagnostics.error && diagnostics.volume !== undefined) {
      emit(0, 'webVolume', {generation: diagnostics.generation, level: volume.valueAsNumber});
    }
  });
  let loadingTimer;
  let controlSignature = '';
  let shortcutsLoading = false;
  const updatePlayerUi = payload => {
    if (volume) {
      const visible = Number.isInteger(payload.volume) && !payload.error;
      volume.parentElement.hidden = !visible;
      volume.disabled = payload.loading || !visible;
      if (visible) {
        volume.value = String(payload.volume);
        volume.setAttribute('aria-valuetext', payload.volume + '%');
      }
    }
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
          button.setAttribute('tabindex', '-1');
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
      const focusedId = mobileControls.contains(document.activeElement) ? document.activeElement.getAttribute('data-control-id') : null;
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

  let styles;
  function disposeStyles(){
    void styles?.then(bank=>bank.dispose()).catch(()=>{});
    styles=undefined;
  }
  const operations = {
    async graphicsStatus({requested,style,status,scene,bytes}){
      if(viewportCanvas) Object.assign(viewportCanvas.dataset,{
        requestedStyle:requested,graphicsStyle:style,graphicsStatus:status,graphicsMap:scene,textureBytes:String(bytes)
      });
      return null;
    },
    async styleAsset({resourceId}){
      if(!styles) {
        styles=fetch(new URL('assets/styles/manifest.json',baseUrl)).then(async response=>{
          if(!response.ok) throw new Error('增强资源目录不可用');
          const catalog=await response.json();
          if(catalog.version!==2)throw new Error('增强资源版本不匹配');
          return new VerifiedAssets(catalog,baseUrl);
        });
        const current=styles;
        void current.catch(()=>{if(current===styles)styles=undefined;});
      }
      const bank=await styles;
      const data=await bank.bytes({resourceId});
      if(resourceId==='font'){
        const mask=new Blob([data]).stream().pipeThrough(new DecompressionStream('gzip'));
        return {value:{resourceId},bytes:new Uint8Array(await new Response(mask).arrayBuffer())};
      }
      if(!resourceId.startsWith('art/'))return {value:{resourceId},bytes:new Uint8Array(data)};
      const image=await createImageBitmap(new Blob([data],{type:'image/webp'}));
      try {
        const {width,height}=image;
        const context=new OffscreenCanvas(width,height).getContext('2d',{willReadFrequently:true});
        if(!context)throw new Error('无法解码背景图');
        context.drawImage(image,0,0);
        return {value:{resourceId,width,height},bytes:new Uint8Array(context.getImageData(0,0,width,height).data.buffer)};
      } finally {image.close();}
    },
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
      disposeStyles(); assets?.dispose(); videos?.close(); assets = new VerifiedAssets(manifest, baseUrl); videos = new VideoFrames(assets);
      let settings = {}, storageError = null;
      try { settings = await (await getStorage()).settings(); }
      catch (error) { storageError = failure(error); }
      storageWarning(storageError);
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
        const labels = new Set((payload.controls ?? []).filter(control => control.enabled).map(control => control.label));
        canvas.setAttribute('aria-description', [...labels].join('，'));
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
    async save(payload) {
      const {slot, contentId, expected, summary, migration} = payload;
      return (await getStorage()).save(slot, payload.payload, contentId, expected, summary, migration);
    },
    async migrate(payload) { return operations.save(payload); },
    async loadLegacy({slot, contentId, expected}) {
      return (await getStorage()).loadLegacy(slot, contentId, expected);
    },
    async archiveLegacy({record, contentId}) {
      return (await getStorage()).archiveLegacy(record, contentId);
    },
    async listSaves({contentId}) {
      try {
        const list = await (await getStorage()).list(contentId);
        storageWarning(null);
        return list;
      } catch (error) {
        storageWarning(error);
        throw error;
      }
    },
    async commitImport({slot, record, contentId, expected}) {
      return (await getStorage()).import(slot, record, contentId, expected);
    },
    async load({slot, contentId, expected}) {
      return (await getStorage()).load(slot, contentId, expected);
    },
    async settingsGet({key}) {
      const db = await getStorage();
      return key ? db.setting(key) : db.settings();
    },
    async settingsSet({key, value}) { return (await getStorage()).setting(key, value); },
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
      const record = await (await getStorage()).load(payload.slot, payload.contentId, payload.expected);
      if (!record) throw new Error('还没有可以导出的存档。');
      return record;
    },
    async download(payload) { await validateSave(payload.record, payload.contentId); downloadSave(payload.record); return null; },
    async exportCurrent({slot, payload}) {
      checkSlot(slot);
      // Already validated by GameSession. No database access, even on quota failure.
      downloadSave({format: SAVE_FORMAT, slot, payload});
      return null;
    },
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
      disposeStyles(); assets?.dispose(); videos?.close(); closeIme();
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
      disposed = true; for (const cleanup of cleanups) cleanup(); Reflect.deleteProperty(window, '__virtualLifeBevy');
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
      }).catch(error => emit(id, operation, ['asset','styleAsset', 'videoFrame'].includes(operation) ? { resourceId: payload.resourceId, generation: payload.generation } : null, undefined, failure(error)));
    },
    dispose() {
      disposed = true; for (const cleanup of cleanups) cleanup(); disposeStyles(); assets?.dispose(); videos?.close();
      closeIme(); Reflect.deleteProperty(window, '__virtualLifeBevy');
    },
  };
}
