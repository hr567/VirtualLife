// Playwright verifies decoded video frames after WebGPU composition.
// These oracles verify browser-decoded lossless WebM -> Bevy composition. They
// do not certify the historical IV50 decoder's color conversion or native GUI.
import { test, expect, type Page, type JSHandle, type TestInfo } from './reference';
import { readFileSync } from '../support/resources';
import { png, differingPixels, type Pixels } from './images';
import { noMidSave, control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';

interface MediaObject {
  sha256: string; path: string; bytes: number;
  media: { width: number; height: number; frameRate: string; frames: number; losslessEncoding: boolean; decodedFramesVerified: boolean };
}
interface Manifest { resources: Record<string, { sha256: string }>; objects: MediaObject[] }
interface Caption { text: string; segment: number; durationMs: number }
interface Epilogue {
  movie: string; video: { x: number; y: number; width: number; height: number; sourceHeight: number };
  subtitleRect: [number, number, number, number]; fontSize: number; characterSpacing: number;
  subtitles: [Caption[], Caption[]]; segments: { startMs: number; endMs: number; color: string }[];
}
interface Movie {
  phase: string; clockMs: number; displayedVideoTimeMs: number; videoTimeMs: number;
  outgoingVideoTimeMs?: number;
  displayedSubtitle: number | null; subtitleIndex: number; narrationStarted: boolean;
}
interface EndingPending { kind: string; state: { phase: string; victory: boolean; movie: Movie } }
interface SaveRecord { savedAt: string; payload: string }
interface SavedPayload { state: { pending: EndingPending }; presentation?: unknown }
interface GlyphStrike { height: number; offset: number; rowBytes: number; bytesPerGlyph: number }
interface GlyphCatalog {
  formatVersion: number; pixelFormat: string; resource: string; bytes: number; glyphCount: number;
  characters: string; halfWidthCharacters: string; narrowCharacters: string; strikes: GlyphStrike[];
}
interface ReferenceVideo { video: HTMLVideoElement; canvas: HTMLCanvasElement; url: string; frame: number }
interface MediaAudit { type: string; element: number; source: string; readyState: number }
declare global { interface Window { readonly __endingMediaAudit?: readonly MediaAudit[] } }

test.afterEach(async ({ page }, info) => {
  if (!/^(ending WebM frames|defeat selects)/.test(info.title)) return;
  const expected = 'webgpu';
  const canvas = page.locator('#game-canvas');
  await expect(canvas).toHaveAttribute('data-renderer', expected);
  await info.attach('verified-renderer', { body: JSON.stringify({ expected, actual: await canvas.getAttribute('data-renderer') }), contentType: 'application/json' });
});

const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as Manifest;
const epilogue = (JSON.parse(readFileSync('assets/catalog/rules.json', 'utf8')) as { epilogue: Epilogue }).epilogue;
const originalSubtitle = (JSON.parse(readFileSync('tests/fixtures/original-ending-subtitle.json', 'utf8')) as {
  subtitle: { rect: [number, number, number, number]; flags: number; flagsName: string; imported: { name: string } };
}).subtitle;
const movieObject = object(epilogue.movie);
const [rateNumerator, rateDenominator] = movieObject.media.frameRate.split('/').map(Number);
const fps = rateNumerator! / rateDenominator!;
let glyphData: {
  metadata: GlyphCatalog; bits: Buffer; index: Map<string, number>; half: Set<string>; narrow: Set<string>;
} | undefined;

function object(resource: string): MediaObject {
  const hash = manifest.resources[resource]?.sha256;
  const value = manifest.objects.find(value => value.sha256 === hash);
  if (!value) throw new Error(`Missing verified media object ${resource}`);
  return value;
}
function assertPublicMovieFixture(): void {
  expect(originalSubtitle).toMatchObject({ flags: 1, flagsName: 'DT_CENTER', imported: { name: 'DrawTextA' } });
  expect(epilogue.subtitleRect).toEqual(originalSubtitle.rect);
  const list = JSON.parse(readFileSync('output/bevy-scenarios/manifest.json', 'utf8')) as { scenarios: { id: string; source: string; statePhase?: string }[] };
  const entry = list.scenarios.find(row => row.id === 'activity-ending-movie');
  expect(entry).toBeDefined(); expect(entry!.source).toMatch(/^output\/life-probes\//);
  expect(entry!.statePhase).toBe('movie');
  const envelope = JSON.parse(readFileSync(scenario('activity-ending-movie'), 'utf8')) as SaveRecord;
  const payload = JSON.parse(envelope.payload) as SavedPayload;
  expect(payload.state.pending).toMatchObject({ kind: 'ending', state: { phase: 'movie', movie: { clockMs: 0, displayedVideoTimeMs: 0 } } });
  expect(movieObject.media).toMatchObject({ width: 640, height: 180, losslessEncoding: true, decodedFramesVerified: true });
  expect(fps).toBe(24);
}
async function ending(page: Page): Promise<EndingPending> {
  const pending = (await diagnostic(page)).snapshot.pending as EndingPending;
  expect(pending).toMatchObject({ kind: 'ending', state: { phase: 'movie' } });
  return pending;
}
async function frames(page: Page, count = 2): Promise<void> {
  await page.evaluate(async count => {
    for (let i = 0; i < count; i++) await new Promise<void>(resolve => requestAnimationFrame(() => resolve()));
  }, count);
}
async function clock(page: Page, frameMs: number): Promise<void> {
  await ready(page);
  await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({ frameMs }), frameMs);
  await frames(page); await ready(page);
}

function videoImage(page: Page): Promise<string> {
  return page.locator('#game-canvas').evaluate(async (element: HTMLCanvasElement) => {
    await window.__gpuFrames.drain();
    const rgba = window.__gpuFrames.read(element).getImageData(0, 80, 640, 120).data;
    return Array.from({ length: Math.ceil(rgba.length / 32768) }, (_, index) =>
      String.fromCharCode(...rgba.subarray(index * 32768, (index + 1) * 32768))).join('');
  });
}

test('final battle opening holds the preceding image through an empty AVI sample', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-battle-final-opening');
  // This public capture still displays the shopkeeper's last line. The
  // first opening tick dismisses it and establishes video time zero.
  const opening = async () => (await inspectState(page)).state.pending.state;
  expect((await opening()).shopFarewell).toBeTruthy();
  await clock(page, 1);
  const started = await opening();
  expect(started.shopFarewell).toBeFalsy();
  expect(started.clockMs).toBe(started.openingStartedMs);
  const held = await videoImage(page);
  await clock(page, 42);
  expect(await videoImage(page)).toBe(held);
  await clock(page, 1208);
  expect(await videoImage(page)).not.toBe(held);
  expect(errors).toEqual([]);
});

test('ending loop holds the preceding image at a missing video timestamp on a long tick', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page);
  await freeze(page);
  const images = [];
  // Each route starts before the subtitle loop rewinds at three seconds.
  for (const time of [3042, 3084, 3125]) {
    await importScenario(page, 'activity-ending-movie');
    await clock(page, time);
    expect((await ending(page)).state.movie.displayedVideoTimeMs).toBe(time);
    images.push(await videoImage(page));
  }
  expect(images[1]).toBe(images[0]);
  expect(images[2]).not.toBe(images[1]);
  expect(errors).toEqual([]);
});
async function referenceVideo(page: Page, sourceObject = movieObject): Promise<JSHandle<ReferenceVideo>> {
  const url = new URL(sourceObject.path, page.url()).href;
  return page.evaluateHandle(async ({ url, hash }) => {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`Reference WebM fetch ${response.status}`);
    const bytes = await response.arrayBuffer();
    const actual = Array.from(new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)), byte => byte.toString(16).padStart(2, '0')).join('');
    if (actual !== hash) throw new Error('Reference decoder received different WebM bytes');
    const video = document.createElement('video');
    video.hidden = true; video.muted = true; video.playsInline = true; video.preload = 'auto';
    document.body.append(video);
    const blob = URL.createObjectURL(new Blob([bytes], { type: 'video/webm' }));
    await new Promise<void>((resolve, reject) => {
      video.addEventListener('loadeddata', () => resolve(), { once: true });
      video.addEventListener('error', () => reject(new Error('Independent reference video decode failed')), { once: true });
      video.src = blob; video.load();
    });
    video.pause();
    const canvas = document.createElement('canvas');
    canvas.width = video.videoWidth; canvas.height = video.videoHeight;
    return { video, canvas, url: blob, frame: -1 };
  }, { url, hash: sourceObject.sha256 });
}
async function decode(reference: JSHandle<ReferenceVideo>, frame: number): Promise<{ pixels: Pixels; encoded: Buffer }> {
  // Use an independent midpoint seek. seeked alone may still expose the old
  // drawable frame, so also require the requested compositor timestamp.
  const encoded = await reference.evaluate(async (state, { frame, fps }) => {
    const { video, canvas } = state;
    const seconds = Math.min((frame + 0.5) / fps, video.duration - 0.5 / fps);
    if (state.frame !== frame) await new Promise<void>((resolve, reject) => {
      let seeked = false, matched = false, callback = 0;
      const finish = (error?: Error) => {
        clearTimeout(timeout); video.cancelVideoFrameCallback(callback);
        video.removeEventListener('seeked', onSeeked); video.removeEventListener('error', onError);
        if (error) reject(error); else resolve();
      };
      const onSeeked = () => { seeked = true; if (matched) finish(); };
      const onError = () => finish(new Error('Independent reference seek failed'));
      const onFrame = (_now: number, metadata: VideoFrameCallbackMetadata) => {
        if (Math.round(metadata.mediaTime * fps) === frame) { matched = true; if (seeked) finish(); }
        else callback = video.requestVideoFrameCallback(onFrame);
      };
      const timeout = setTimeout(() => finish(new Error(`Independent reference frame ${frame} was not presented`)), 20_000);
      video.addEventListener('seeked', onSeeked, { once: true });
      video.addEventListener('error', onError, { once: true });
      callback = video.requestVideoFrameCallback(onFrame);
      video.currentTime = seconds;
    });
    state.frame = frame;
    const context = canvas.getContext('2d', { willReadFrequently: true });
    if (!context) throw new Error('Reference decoder has no 2D canvas');
    context.drawImage(video, 0, 0);
    return canvas.toDataURL('image/png').split(',')[1]!;
  }, { frame, fps });
  const bytes = Buffer.from(encoded, 'base64');
  return { pixels: png(bytes), encoded: bytes };
}
async function dispose(reference: JSHandle<ReferenceVideo>): Promise<void> {
  await reference.evaluate(({ video, url }) => { video.pause(); video.removeAttribute('src'); video.load(); video.remove(); URL.revokeObjectURL(url); });
  await reference.dispose();
}
function expectedPicture(source: Pixels): Pixels {
  const target: Pixels = { width: 640, height: 480, rgba: new Uint8Array(640 * 480 * 4) };
  for (let i = 3; i < target.rgba.length; i += 4) target.rgba[i] = 255;
  const b = epilogue.video;
  for (let y = 0; y < b.height; y++) for (let x = 0; x < b.width; x++) {
    const src = (Math.floor(y * source.height / b.height) * source.width + Math.floor(x * source.width / b.width)) * 4;
    const dst = ((y + b.y) * target.width + x + b.x) * 4;
    target.rgba.set(source.rgba.subarray(src, src + 4), dst);
  }
  return target;
}
function expectedFrame(source: Pixels, pending: EndingPending, centered = true): Pixels {
  const target = expectedPicture(source);
  const displayed = pending.state.movie.displayedSubtitle;
  if (displayed !== null) {
    const caption = epilogue.subtitles[Number(pending.state.victory)]![displayed];
    if (caption?.text) subtitle(target, caption, centered);
  }
  return target;
}
function subtitle(target: Pixels, caption: Caption, centered: boolean): void {
  glyphData ??= (() => {
    const metadata = JSON.parse(readFileSync('assets/catalog/glyphs.json', 'utf8')) as GlyphCatalog;
    const bits = readFileSync(object(metadata.resource).path);
    const characters = Array.from(metadata.characters);
    expect(metadata).toMatchObject({ formatVersion: 2, pixelFormat: 'mono1' });
    expect(characters.length).toBe(metadata.glyphCount);
    expect(new Set(characters).size).toBe(metadata.glyphCount);
    expect(bits.length).toBe(metadata.bytes);
    for (const strike of metadata.strikes) {
      expect(strike.rowBytes).toBe(Math.ceil(strike.height / 8));
      expect(strike.bytesPerGlyph).toBe(strike.rowBytes * strike.height);
      expect(strike.offset + metadata.glyphCount * strike.bytesPerGlyph).toBeLessThanOrEqual(bits.length);
    }
    return {
      metadata, bits, index: new Map(characters.map((ch, index) => [ch, index])),
      half: new Set(Array.from(metadata.halfWidthCharacters)), narrow: new Set(Array.from(metadata.narrowCharacters)),
    };
  })();
  const { metadata, bits, index, half, narrow } = glyphData;
  const size = epilogue.fontSize;
  const strike = [...metadata.strikes].sort((a, b) => Math.abs(a.height - size) - Math.abs(b.height - size) || a.height - b.height)[0];
  expect(strike).toBeDefined();
  const [left, top, right, bottom] = originalSubtitle.rect;
  const color = epilogue.segments[caption.segment]!.color;
  const rgb = [1, 3, 5].map(at => parseInt(color.slice(at, at + 2), 16));
  expect(caption.text).not.toContain('\n'); // Both original caption tables contain single lines.
  const glyphs = Array.from(caption.text, ch => {
    const character = index.has(ch) ? ch : index.has('□') ? '□' : '?';
    const glyphIndex = index.get(character);
    expect(glyphIndex, `Missing bundled bitmap glyph ${ch}`).toBeDefined();
    const sourceWidth = narrow.has(character) ? Math.max(1, Math.ceil(strike!.height / 2) - 1)
      : half.has(character) ? Math.ceil(strike!.height / 2) : strike!.height;
    const width = narrow.has(character) ? Math.max(1, Math.floor(size / 2) - 1)
      : half.has(character) ? Math.floor(size / 2) : size;
    const advance = width + 1; // The original caption requests bold text.
    return { glyphIndex: glyphIndex!, sourceWidth, width, advance };
  });
  // The PE passes DT_CENTER, with no word-wrap flag. Measure using the approved
  // bundled font's own advances, independently of the engine text renderer.
  const lineWidth = glyphs.reduce((sum, glyph) => sum + glyph.advance, 0)
    + Math.max(0, glyphs.length - 1) * epilogue.characterSpacing;
  let x = left + (centered ? Math.trunc((right - left - lineWidth) / 2) : 0);
  for (const { glyphIndex, sourceWidth, width, advance } of glyphs) {
    // Read the bundled 1bpp cells directly. This oracle neither invokes the
    // engine's font renderer nor uses an installed/browser font.
    const sample = (gx: number, gy: number): boolean => {
      if (gx < 0 || gx >= width) return false;
      const sx = Math.floor(gx * sourceWidth / width), sy = Math.floor(gy * strike!.height / size);
      const byte = strike!.offset + glyphIndex! * strike!.bytesPerGlyph + sy * strike!.rowBytes + Math.floor(sx / 8);
      return (bits[byte]! & (128 >> (sx % 8))) !== 0;
    };
    for (let gy = 0; gy < size && top + gy < bottom; gy++) for (let gx = 0; gx < advance && x + gx < right; gx++) {
      if (x + gx < left) continue;
      if (!sample(gx, gy) && !(gx > 0 && sample(gx - 1, gy))) continue;
      const to = ((top + gy) * target.width + x + gx) * 4;
      for (let c = 0; c < 3; c++) target.rgba[to + c] = rgb[c]!;
    }
    x += advance + epilogue.characterSpacing;
  }
}
async function assertMoviePixels(page: Page, reference: JSHandle<ReferenceVideo>, info: TestInfo, name: string, sourceObject = movieObject): Promise<Pixels> {
  const pending = await ending(page);
  const movie = pending.state.movie;
  const frame = Math.floor((movie.outgoingVideoTimeMs ?? movie.displayedVideoTimeMs) * fps / 1000);
  const source = await decode(reference, frame);
  expect(source.pixels).toMatchObject({ width: sourceObject.media.width, height: sourceObject.media.height });
  const expected = expectedFrame(source.pixels, pending);
  let actual!: Pixels;
  // Diagnostics can publish before the canvas has presented the composed pixels.
  // Keep the clock frozen and require the exact frame, rather than an old one.
  await expect.poll(async () => {
    actual = png(await page.locator('#game-canvas').screenshot({ path: info.outputPath(`${name}-bevy.png`) }));
    return differingPixels(actual, expected);
  }, { message: `Decoded frame ${frame}, nearest-neighbor video and bundled bitmap subtitle pixels` }).toBe(0);
  const caption = pending.state.movie.displayedSubtitle;
  if (caption !== null && epilogue.subtitles[Number(pending.state.victory)]![caption]?.text) {
    const leftAligned = expectedFrame(source.pixels, pending, false);
    expect(differingPixels(expected, leftAligned), 'The subtitle oracle must distinguish original DT_CENTER from the former left alignment').toBeGreaterThan(0);
    expect(differingPixels(actual, leftAligned), 'The rendered subtitle must reject the former left alignment').toBeGreaterThan(0);
  }
  await info.attach(`${name}-independent-browser-frame-${frame}`, { body: source.encoded, contentType: 'image/png' });
  await info.attach(`${name}-clock`, { body: Buffer.from(JSON.stringify({ sourceSha256: sourceObject.sha256, frame, movie: pending.state.movie, boundary: 'Browser WebM decode to Bevy composition only; historical IV50 colors are not certified.' }, null, 2)), contentType: 'application/json' });
  return actual;
}

test('ending WebM frames, full-height scaling and fixed subtitles follow the original clock without extended save shortcuts', async ({ page }, info) => {
  assertPublicMovieFixture();
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page); await freeze(page); await importScenario(page, 'activity-ending-movie');
  expect((await ending(page)).state.movie).toMatchObject({ clockMs: 0, displayedVideoTimeMs: 0, displayedSubtitle: null, narrationStarted: false });
  let reference = await referenceVideo(page);
  await assertMoviePixels(page, reference, info, 'movie-first-frame');
  await clock(page, 200);
  expect((await ending(page)).state.movie).toMatchObject({ clockMs: 200, displayedVideoTimeMs: 200, narrationStarted: false });
  await assertMoviePixels(page, reference, info, 'movie-200ms');
  await clock(page, 1);
  expect((await ending(page)).state.movie).toMatchObject({ clockMs: 201, narrationStarted: true });
  await clock(page, 501);
  expect((await ending(page)).state.movie).toMatchObject({ clockMs: 702, subtitleIndex: 1, displayedSubtitle: 0 });
  await clock(page, 1);
  const before = await ending(page);
  expect(before.state.movie).toMatchObject({ clockMs: 703, displayedVideoTimeMs: 703, displayedSubtitle: 1 });
  expect(epilogue.subtitles[Number(before.state.victory)]![1]!.text.length).toBeGreaterThan(0);
  const beforePixels = await assertMoviePixels(page, reference, info, 'movie-first-caption');
  expect(Array.from(beforePixels.rgba).some((value, i) => i % 4 !== 3 && value > 0)).toBe(true);
  await frames(page, 8); expect(await ending(page)).toEqual(before);
  await noMidSave(page);
  expect(await ending(page)).toEqual(before);
  const restoredPixels = await assertMoviePixels(page, reference, info, 'movie-restored-caption');
  expect(differingPixels(restoredPixels, beforePixels)).toBe(0);
  await dispose(reference); expect(errors).toEqual([]);
});

test('defeat selects its original 280-frame outro and finishes at its own final frame', async ({ page }, info) => {
  const errors = await open(page); await freeze(page); await importScenario(page, 'activity-ending-movie');
  await page.setViewportSize({ width: 640, height: 480 }); await ready(page);
  const loss = object('derived/proepi/aopen03.webm');
  expect(loss.media).toMatchObject({ frames: 280, frameRate: '24/1', losslessEncoding: true, decodedFramesVerified: true });
  expect((await ending(page)).state.victory).toBe(false);
  await clock(page, 201);
  for (const row of epilogue.subtitles[0]) await clock(page, row.durationMs + 1);
  const before = (await ending(page)).state.movie;
  expect(before).toMatchObject({ phase: 'subtitles', subtitleIndex: epilogue.subtitles[0].length });
  await clock(page, 50);
  expect((await ending(page)).state.movie).toMatchObject({
    phase: 'outro', videoTimeMs: 0, displayedVideoTimeMs: 0, displayedSubtitle: null,
    outgoingVideoTimeMs: before.videoTimeMs + 50,
  });
  const outgoing = await referenceVideo(page);
  await assertMoviePixels(page, outgoing, info, 'defeat-outgoing-without-caption');
  await dispose(outgoing);
  await clock(page, 1);
  expect((await ending(page)).state.movie.outgoingVideoTimeMs).toBeUndefined();
  const reference = await referenceVideo(page, loss);
  await assertMoviePixels(page, reference, info, 'defeat-outro-first', loss);
  await clock(page, 11_665);
  expect((await ending(page)).state.movie).toMatchObject({ phase: 'outro', videoTimeMs: 11_666, displayedVideoTimeMs: 11_666 });
  const last = await assertMoviePixels(page, reference, info, 'defeat-outro-last', loss);
  await clock(page, 1);
  const pending = (await diagnostic(page)).snapshot.pending as EndingPending | null;
  expect(pending?.kind !== 'ending' || pending.state.phase !== 'movie').toBe(true);
  expect((await inspectState(page)).presentation.runtime.sequence?.cues[0]?.kind).toBe('ending-movie-clear');
  const cleared = png(await page.locator('#game-canvas').screenshot());
  expect(differingPixels(last, cleared)).toBe(0);
  await clock(page, 1);
  expect((await inspectState(page)).presentation.runtime.sequence?.cues[0]?.kind).not.toBe('ending-movie-clear');
  await dispose(reference); expect(errors).toEqual([]);
});

async function platformVideoProbe(page: Page) {
  // This page imports unbundled source. Give the browser the same package
  // aliases as Vite and keep relative imports beside their original modules.
  const { imports } = JSON.parse(readFileSync('package.json', 'utf8')) as { imports: Record<string, string> };
  await page.route('**/__video-frame-probe__', route => route.fulfill({
    contentType: 'text/html',
    body: `<!doctype html><title>Video frame readiness</title><script type="importmap">${JSON.stringify({ imports })}</script>`,
  }));
  await page.goto('./__video-frame-probe__');
  const platform = './frontend/src/platform.js';
  for (const path of [platform, ...Object.values(imports)]) {
    await page.route(new URL(path, page.url()).href, route => route.fulfill({ contentType: 'text/javascript', path }));
  }
  const moduleUrl = new URL(platform, page.url()).href;
  return page.evaluateHandle(async moduleUrl => {
    const { createPlatform } = await import(moduleUrl);
    interface Response { id: number; error: string | null; bytes: Uint8Array }
    const pending = new Map<number, { resolve: (response: Response) => void; reject: (error: Error) => void }>();
    let nextId = 1;
    const platform = createPlatform((response: Response) => {
      const waiting = pending.get(response.id);
      if (!waiting) return;
      pending.delete(response.id);
      if (response.error) waiting.reject(new Error(response.error)); else waiting.resolve(response);
    });
    const request = (operation: string, payload: Record<string, unknown> = {}) => new Promise<Response>((resolve, reject) => {
      const id = nextId++; pending.set(id, { resolve, reject }); platform.request(id, operation, payload);
    });
    await request('init', { baseUrl: new URL('./', location.href).href });
    return { request, close: () => platform.dispose() };
  }, moduleUrl);
}

test('platform video decoding publishes exact first, interior, last and repeated frames', async ({ page }, info) => {
  // Exercise the actual platform module in a small page, without the game's
  // frame cache hiding a stale decoder response. The independent oracle still
  // hashes and decodes the verified WebM through its own video element.
  const probe = await platformVideoProbe(page);
  const loss = object('derived/proepi/aopen03.webm'), reference = await referenceVideo(page, loss);
  const samples: { trial: number; frame: number; differing: number }[] = [];
  try {
    for (let trial = 0; trial < 8; trial++) {
      await probe.evaluate(async probe => { await probe.request('videoClose'); });
      for (const frame of [0, 1, 2, 4, 17, 138, 275, 279, 279, 0, 0]) {
        const encoded = await probe.evaluate(async (probe, frame) => {
          const result = await probe.request('videoFrame', { resourceId: 'derived/proepi/aopen03.webm', frame, fps: 24 });
          const canvas = document.createElement('canvas'); canvas.width = 640; canvas.height = 180;
          const context = canvas.getContext('2d')!;
          context.putImageData(new ImageData(new Uint8ClampedArray(result.bytes), 640, 180), 0, 0);
          return canvas.toDataURL('image/png').split(',')[1]!;
        }, frame);
        const actual = png(Buffer.from(encoded, 'base64')), expected = await decode(reference, frame);
        const differing = differingPixels(actual, expected.pixels);
        samples.push({ trial, frame, differing });
        expect(differing, `Decoder trial ${trial}, frame ${frame}`).toBe(0);
      }
    }
    await info.attach('exact-platform-video-frames', { body: JSON.stringify(samples), contentType: 'application/json' });
  } finally { await dispose(reference); await probe.evaluate(probe => probe.close()); await probe.dispose(); }
});

test('a failed video seek cannot reuse the earlier frame cache on retry', async ({ page }, info) => {
  const probe = await platformVideoProbe(page);
  try {
    const result = await probe.evaluate(async probe => {
      // Observe the actual decoder element while its first frame is loaded.
      const originalCreate = document.createElement;
      let decoder: HTMLVideoElement | undefined;
      document.createElement = function (tag: string, options?: ElementCreationOptions) {
        const element = originalCreate.call(document, tag, options);
        if (element instanceof HTMLVideoElement) decoder = element;
        return element;
      } as typeof document.createElement;
      const resourceId = 'derived/proepi/aopen03.webm';
      const first = await probe.request('videoFrame', { resourceId, frame: 0, fps: 24 })
        .finally(() => { document.createElement = originalCreate; });
      if (!decoder) throw new Error('The platform did not create a video decoder');
      const video = decoder;
      const moved = new Promise<number>((resolve, reject) => {
        let callback = 0;
        const timeout = setTimeout(() => { video.cancelVideoFrameCallback(callback); reject(new Error('The failed seek did not move the decoder')); }, 10_000);
        const observe = (_now: number, metadata: VideoFrameCallbackMetadata) => {
          if (Math.round(metadata.mediaTime * 24) === 279) { clearTimeout(timeout); resolve(metadata.mediaTime); }
          else callback = video.requestVideoFrameCallback(observe);
        };
        callback = video.requestVideoFrameCallback(observe);
      });
      // The native seek moves the video, but its operation fails before the
      // platform accepts a compositor frame. No game state or pixels are set.
      video.addEventListener('seeked', () => video.dispatchEvent(new Event('error')), { once: true, capture: true });
      const error = await probe.request('videoFrame', { resourceId, frame: 279, fps: 24 })
        .then(() => null, (error: Error) => error.message);
      const failedSeekTime = await moved;
      const recovered = await probe.request('videoFrame', { resourceId, frame: 0, fps: 24 });
      let differing = 0;
      for (let i = 0; i < first.bytes.length; i += 4) {
        if (first.bytes[i] !== recovered.bytes[i] || first.bytes[i + 1] !== recovered.bytes[i + 1] || first.bytes[i + 2] !== recovered.bytes[i + 2]) differing++;
      }
      return { error, failedSeekTime, recoveredTime: video.currentTime, differing, bytes: recovered.bytes.length };
    });
    expect(result.error).toMatch(/影片解码失败/);
    expect(Math.round(result.failedSeekTime * 24)).toBe(279);
    expect(result.recoveredTime).toBeLessThan(1 / 24);
    expect(result.bytes).toBe(640 * 180 * 4);
    expect(result.differing).toBe(0);
    await info.attach('failed-video-seek-recovery', { body: JSON.stringify(result), contentType: 'application/json' });
  } finally { await probe.evaluate(probe => probe.close()); await probe.dispose(); }
});

test.describe('controlled media network', () => {
// page.route does not intercept Service-Worker-owned requests. Isolate only
// this network-delay test; the normal media case and offline suite retain SW.
// https://playwright.dev/docs/api/class-page#page-route
test.use({ serviceWorkers: 'block' });
test('startup samples whether Escape is still held after the input batch', async ({ page }) => {
  await page.goto('./');
  await expect.poll(async () => (await diagnostic(page)).controls
    .some(control => control.label === '跳过开场影片')).toBe(true);
  await freeze(page);
  await ready(page, true);
  await page.locator('#game-canvas').focus();

  await page.evaluate(() => {
    const canvas = document.querySelector('#game-canvas')!;
    for (const type of ['keydown', 'keyup']) {
      canvas.dispatchEvent(new KeyboardEvent(type, { key: 'Escape', code: 'Escape', bubbles: true }));
    }
    window.__virtualLifeBevy!.input!({ frameMs: 200 });
  });
  await frames(page);
  await ready(page, true);
  const opening = (await diagnostic(page)).controls.map(control => control.label);

  await page.keyboard.down('Escape');
  try {
    await expect.poll(async () => (await diagnostic(page)).controls
      .some(control => control.label === '开始新游戏')).toBe(true);
  } finally {
    await page.keyboard.up('Escape');
  }
  expect(opening).toContain('跳过开场影片');
});

test('new-game video keeps the first clip visible until the next clip is ready', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const secondClip = object('derived/proepi/aopen02.webm');
  let requested = false;
  let allowVideo!: () => void;
  const gate = new Promise<void>(resolve => { allowVideo = resolve; });
  const match = (url: URL) => url.pathname.endsWith('/' + secondClip.path);
  await page.route(match, async route => {
    requested = true;
    await gate;
    await route.continue();
  });
  try {
    const errors = await open(page);
    await freeze(page);
    await control(page, '开始新游戏');
    await control(page, '姓名');
    const name = page.getByRole('textbox', { name: '角色姓名' });
    await name.fill('影片回归');
    await name.press('Enter');
    await control(page, '确定');
    await expect.poll(async () => (await diagnostic(page)).screen).toBe('Game');
    await ready(page);
    await clock(page, 1);
    await clock(page, 5333);
    const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0];
    expect(await cue()).toMatchObject({ kind: 'prologue', elapsed_ms: 5333 });
    const canvas = page.locator('#game-canvas');
    const readFrame = () => canvas.evaluate((element: HTMLCanvasElement) => {
      const rgba = window.__gpuFrames.read(element).getImageData(0, 0, 640, 480).data;
      let visiblePixels = 0;
      for (let i = 0; i < rgba.length; i += 4) {
        if (rgba[i] || rgba[i + 1] || rgba[i + 2]) visiblePixels++;
      }
      return { visiblePixels, png: window.__gpuFrames.read(element).canvas.toDataURL().split(',')[1]! };
    });
    const first = await readFrame();
    expect(first.visiblePixels).toBeGreaterThan(100_000);

    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 42 }));
    await expect.poll(async () => (await cue())?.elapsed_ms).toBe(5375);
    await expect.poll(() => requested).toBe(true);
    await expect.poll(async () => (await diagnostic(page)).loading).toBe(true);
    await frames(page);
    const retained = await readFrame();

    allowVideo();
    await ready(page);
    const second = await readFrame();
    for (const [label, frame] of [['first-clip', first], ['while-loading', retained], ['second-clip', second]] as const) {
      await info.attach(`${label}-${frame.visiblePixels}-visible-pixels`, {
        body: Buffer.from(frame.png, 'base64'), contentType: 'image/png',
      });
    }
    expect(second.visiblePixels).toBeGreaterThan(100_000);
    expect(second.png === first.png).toBe(false);
    expect(retained.png === first.png, 'the submitted first clip stays on the canvas while the next clip decodes').toBe(true);
    expect(errors).toEqual([]);
  } finally {
    allowVideo();
    await page.unroute(match);
  }
});

test('new-life captions advance while a single decoded picture is delayed', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  await page.addInitScript(() => {
    const gate = { armed: false, waiting: false, delivered: -1, open: () => {} };
    Object.assign(window, { captionDecodeGate: gate });
    const prototype = HTMLVideoElement.prototype;
    const request = prototype.requestVideoFrameCallback;
    prototype.requestVideoFrameCallback = function (callback) {
      // The independent reference decoder is attached to the document.
      if (this.isConnected) return request.call(this, callback);
      return request.call(this, (now, metadata) => {
        const frame = Math.round(metadata.mediaTime * 24);
        const deliver = () => { gate.delivered = frame; callback(now, metadata); };
        if (gate.armed && frame === 43) {
          gate.waiting = true;
          gate.open = () => { gate.armed = false; gate.waiting = false; deliver(); };
        } else {
          deliver();
        }
      });
    };
  });
  const errors = await open(page);
  await freeze(page);
  await control(page, '开始新游戏');
  await control(page, '姓名');
  const name = page.getByRole('textbox', { name: '角色姓名' });
  await name.fill('字幕回归');
  await name.press('Enter');
  await control(page, '确定');
  for (const step of [1, 5333, 42, 201, 501, 1071]) await clock(page, step);
  type Gate = { armed: boolean; waiting: boolean; delivered: number; open: () => void };
  const gate = async () => page.evaluate(() => {
    const { waiting, delivered } = (window as unknown as { captionDecodeGate: Gate }).captionDecodeGate;
    return { waiting, delivered };
  });
  await expect.poll(gate).toMatchObject({ waiting: false, delivered: 42 });
  // Decoder delivery can precede Bevy's upload and asynchronous GPU readback.
  // Verify the actual retained picture before blocking the next decode.
  const reference = await referenceVideo(page);
  let oldPicture: string;
  try {
    const picture = expectedPicture((await decode(reference, 42)).pixels);
    oldPicture = Buffer.from(picture.rgba.subarray(80 * 640 * 4, 200 * 640 * 4)).toString('latin1');
    await expect.poll(async () => await videoImage(page) === oldPicture,
      { message: 'The retained video strip matches independently decoded frame 42' }).toBe(true);
  } finally {
    await dispose(reference);
  }
  const canvas = page.locator('#game-canvas');
  const subtitle = () => canvas.evaluate(async (element: HTMLCanvasElement) => {
    await window.__gpuFrames.drain();
    const rgba = window.__gpuFrames.read(element).getImageData(0, 430, 640, 25).data;
    return rgba.reduce((sum, value, index) => index % 4 === 3 ? sum : sum + value, 0);
  });
  const oldText = await subtitle();
  await page.evaluate(() => {
    (window as unknown as { captionDecodeGate: Gate }).captionDecodeGate.armed = true;
    window.__virtualLifeBevy!.input!({ frameMs: 19 });
  });
  try {
    await expect.poll(gate).toMatchObject({ waiting: true, delivered: 42 });
    await expect.poll(async () => (await diagnostic(page)).loading).toBe(false);
    await expect.poll(subtitle).not.toBe(oldText);
    await clock(page, 120);
    await clock(page, 100);
    const cue = (await inspectState(page)).presentation.runtime.sequence?.cues[0];
    expect(cue.data.movie).toMatchObject({ clockMs: 2012, displayedSubtitle: 2 });
    expect(await videoImage(page) === oldPicture, 'Frame 42 remains displayed while frame 43 is blocked').toBe(true);
    await canvas.screenshot({ path: info.outputPath('captions-with-delayed-video-frame.png') });
  } finally {
    await page.evaluate(() => (window as unknown as { captionDecodeGate: Gate }).captionDecodeGate.open());
  }
  await expect.poll(async () => (await gate()).delivered).toBeGreaterThan(42);
  expect(errors).toEqual([]);
});

test('new-game entry submits a complete bare map before waiting for the light', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const terrain = object('cd/data/map/park/park.m11');
  const light = object('install/ani/light01.flc');
  const hold = async (asset: MediaObject) => {
    let release!: () => void;
    let requested = false;
    const waiting = new Promise<void>(resolve => { release = resolve; });
    await page.route(url => url.pathname.endsWith('/' + asset.path), async route => {
      requested = true;
      await waiting;
      await route.continue();
    });
    return { requested: () => requested, release };
  };
  const tileGate = await hold(terrain);
  const lightGate = await hold(light);
  try {
    const errors = await open(page);
    await freeze(page);
    await control(page, '开始新游戏');
    await control(page, '确定');
    const cue = async () => (await inspectState(page)).presentation.runtime.sequence?.cues[0];
    expect(await cue()).toMatchObject({ kind: 'prologue' });
    const trace = await page.evaluateHandle(() => {
      const prototype = window.__gpuFrames;
      const real = prototype.submit;
      const hashes: number[] = [];
      prototype.submit = function (image: ImageData, ...args: number[]) {
        if (image.width === 640 && image.height === 480) {
          let hash = 2166136261;
          for (let i = 0; i < image.data.length; i += 4) {
            for (let c = 0; c < 3; c++) hash = Math.imul(hash ^ image.data[i + c]!, 16777619);
          }
          hashes.push(hash >>> 0);
        }
        Reflect.apply(real, this, [image, ...args]);
      };
      return { hashes, stop: () => { prototype.submit = real; } };
    });
    try {
      // The light request can arrive before mapAsync completes for the
      // preceding submission. Read exactly the work already queued on the GPU.
      const submissions = () => trace.evaluate(async trace => {
        await window.__gpuFrames.drain();
        return trace.hashes;
      });
      // 0045B4C0's four source rectangles at (960, 582), with the
      // original-map-gdi fixture's initial remap and entry palette.
      const complete = 893406505;
      await page.keyboard.down('Escape');
      await frames(page);
      await page.keyboard.up('Escape');
      await expect.poll(tileGate.requested).toBe(true);
      await expect.poll(cue).toMatchObject({ kind: 'light-enter', frame: 0 });
      expect(await submissions()).toEqual([]);
      expect(lightGate.requested()).toBe(false);

      tileGate.release();
      await expect.poll(lightGate.requested).toBe(true);
      expect(await diagnostic(page)).toMatchObject({ loading: true, snapshot: { tileId: 20, turn: 0 } });
      expect(await submissions()).toEqual([complete]);

      lightGate.release();
      await ready(page);
      expect(await cue()).toMatchObject({ kind: 'light-enter', frame: 0 });
      expect(await submissions()).toEqual([complete]);
      for (let step = 0; step < 4 && (await cue()).frame === 0; step++) await clock(page, 1);
      expect(await cue()).toMatchObject({ kind: 'light-enter', frame: 1 });
      expect(await submissions()).toHaveLength(2);
      expect(errors).toEqual([]);
    } finally {
      await trace.evaluate(trace => trace.stop());
      await trace.dispose();
    }
  } finally {
    tileGate.release();
    lightGate.release();
  }
});

test('startup reads Escape held before the opening movie is created', async ({ page }) => {
  let release!: () => void;
  let catalogRequested = false;
  const gate = new Promise<void>(resolve => { release = resolve; });
  const catalog = '**/assets/manifest.json';
  await page.route(catalog, async route => {
    catalogRequested = true;
    await gate;
    await route.continue();
  });
  try {
    await page.goto('./');
    await expect.poll(() => catalogRequested).toBe(true);
    expect((await diagnostic(page)).controls).toHaveLength(0);
    await page.locator('#game-canvas').focus();
    await freeze(page);
    await page.keyboard.down('Escape');
    await frames(page);
    release();
    // 00423430 polls GetAsyncKeyState(VK_ESCAPE)'s high bit. The key must
    // skip the opening while still held, without a new press or release edge.
    await expect.poll(async () => (await diagnostic(page)).controls
      .some(control => control.label === '开始新游戏'), { timeout: 20_000 }).toBe(true);
    await ready(page, true);
  } finally {
    release();
    await page.keyboard.up('Escape');
    await page.unroute(catalog);
  }
});

test('a delayed ending decode keeps its pending activity and ignores the removed F10 shortcut', async ({ page }, info) => {
  assertPublicMovieFixture();
  await page.setViewportSize({ width: 640, height: 480 });
  // Observe native media readiness only. The wrapper calls the original load
  // unchanged and never replaces a game API, message, command or domain state.
  await page.addInitScript(() => {
    const events: MediaAudit[] = [], tracked = new WeakMap<HTMLMediaElement, number>();
    let serial = 0;
    Object.defineProperty(window, '__endingMediaAudit', { get: () => Object.freeze(events.map(event => Object.freeze({ ...event }))) });
    const load = HTMLMediaElement.prototype.load;
    HTMLMediaElement.prototype.load = function () {
      if (this instanceof HTMLVideoElement && !tracked.has(this)) {
        tracked.set(this, ++serial);
        for (const type of ['loadeddata', 'emptied', 'error']) this.addEventListener(type, () => events.push({ type, element: tracked.get(this)!, source: this.currentSrc || this.getAttribute('src') || '', readyState: this.readyState }));
      }
      return load.call(this);
    };
  });
  const errors = await open(page); await freeze(page);
  let release!: () => void, requests = 0, delivered = false;
  const gate = new Promise<void>(resolve => { release = resolve; });
  const match = new RegExp(`/${movieObject.path.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}(?:\\?.*)?$`);
  await page.route(match, async route => {
    requests++; await gate;
    await route.fulfill({ status: 200, contentType: 'video/webm', body: readFileSync(movieObject.path) });
    delivered = true;
  });
  try {
    await control(page,'继续游戏');
    await expect.poll(async()=>(await diagnostic(page)).screen).toBe('Saves');
    const picking=page.waitForEvent('filechooser');await control(page,'导入 .n2');
    await(await picking).setFiles(scenario('activity-ending-movie'));
    await expect.poll(async()=>(await diagnostic(page)).screen).toBe('Game');
    await expect.poll(()=>requests).toBeGreaterThan(0);
    expect((await diagnostic(page)).loading).toBe(true);
    const pending=await ending(page);
    await page.keyboard.press('F10');await frames(page);
    expect((await diagnostic(page)).screen).toBe('Game');expect(await ending(page)).toEqual(pending);
    release();await expect.poll(()=>delivered).toBe(true);await ready(page);
    expect((await diagnostic(page)).screen).toBe('Game');expect(await ending(page)).toEqual(pending);
    const reference=await referenceVideo(page);
    await assertMoviePixels(page,reference,info,'delayed-ending-restored');await dispose(reference);
    await info.attach('late-video-native-media-events', { body: Buffer.from(JSON.stringify(await page.evaluate(() => window.__endingMediaAudit), null, 2)), contentType: 'application/json' });
    expect(errors).toEqual([]);
  } finally { release(); await page.unroute(match); }
});
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/browser/gpu-probe.js"}); });
