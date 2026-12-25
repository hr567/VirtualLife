// Uses unchanged public-route N1 saves and normal browser inputs.
import { test, expect, type Page } from './reference';
import { readFileSync } from '../support/resources';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready, scenario } from './helpers';
import { differingPixels, png } from './images';

interface Option { index: number; text: string; nodeId: number }
interface EventSnapshot { pending: { kind: string; options?: Option[] } | null }
async function snapshot(page: Page): Promise<EventSnapshot> { return (await diagnostic(page)).snapshot as unknown as EventSnapshot; }
async function selected(page: Page): Promise<string | undefined> { return (await diagnostic(page)).controls.find(v=>v.id==='event-choice-submit')?.label; }

function originalAsset(id: string): Buffer {
  const manifest = JSON.parse(readFileSync('assets/manifest.json', 'utf8')) as {
    resources: Record<string, {sha256: string}>;
    objects: {sha256: string; path: string}[];
  };
  const hash = manifest.resources[id]!.sha256;
  return readFileSync(manifest.objects.find(object => object.sha256 === hash)!.path);
}

function firstFlicIndices(bytes: Buffer) {
  const width = bytes.readUInt16LE(8), height = bytes.readUInt16LE(10);
  const indices = new Uint8Array(width * height);
  let frame = 128;
  while (bytes.readUInt16LE(frame + 4) !== 0xf1fa) frame += bytes.readUInt32LE(frame);
  const end = frame + bytes.readUInt32LE(frame);
  let chunk = frame + 16;
  while (chunk < end && bytes.readUInt16LE(chunk + 4) !== 15) chunk += bytes.readUInt32LE(chunk);
  expect(chunk).toBeLessThan(end);
  let offset = chunk + 6;
  for (let y = 0; y < height; y++) {
    const packets = bytes[offset++]!;
    let x = 0;
    for (let packet = 0; packet < packets; packet++) {
      const count = bytes.readInt8(offset++);
      if (count > 0) {
        indices.fill(bytes[offset++]!, y * width + x, y * width + x + count);
        x += count;
      } else {
        for (let i = 0; i < -count; i++) indices[y * width + x++] = bytes[offset++]!;
      }
    }
    expect(x).toBe(width);
  }
  return { width, height, indices };
}

test('N1 selector and dialogue indicator use the shared frame BMP palette', async ({ page }) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const errors = await open(page);
  await freeze(page);
  const frame = originalAsset('install/bmp/frame.bmp');
  expect(frame.readUInt16LE(28)).toBe(8);
  const palette = 14 + frame.readUInt32LE(14);
  for (const [scene, resource, x, y, expectedInk] of [
    ['activity-event-n1-choice', 'install/ani/select.flc', 176, 320, 232],
    ['activity-event-dialogue', 'install/ani/3.flc', 446, 396, 162],
  ] as const) {
    await importScenario(page, scene);
    await ready(page);
    const actual = png(await page.locator('#game-canvas').screenshot());
    const { width, indices } = firstFlicIndices(originalAsset(resource));
    let ink = 0, mismatches = 0;
    for (const [i, index] of indices.entries()) {
      if (index === 1) continue; // 00458760 applies the destination-index key.
      ink++;
      const color = palette + index * 4;
      const at = ((y + Math.floor(i / width)) * 640 + x + i % width) * 4;
      if (actual.rgba[at] !== frame[color + 2]
        || actual.rgba[at + 1] !== frame[color + 1]
        || actual.rgba[at + 2] !== frame[color]) mismatches++;
    }
    expect(ink).toBe(expectedInk);
    expect.soft(mismatches, resource).toBe(0);
  }
  expect(errors).toEqual([]);
});

test('N1 dialogue advances on Enter down and ignores Space', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-event-dialogue');
  await page.locator('#game-canvas').focus();
  await ready(page);
  const before = (await diagnostic(page)).snapshot;
  expect(before.pending).toMatchObject({ kind: 'dialogue', leftPortraitId: 0, rightPortraitId: 0 });

  // 0040B56B/0040B60F only query DIK_RETURN via the last-key reader.
  await page.keyboard.down('Space');
  await ready(page);
  await page.keyboard.up('Space');
  expect((await diagnostic(page)).snapshot).toEqual(before);

  await page.locator('#game-canvas').evaluate(canvas => {
    canvas.dispatchEvent(new KeyboardEvent('keydown', { code: 'Enter', key: 'Enter', bubbles: true }));
    canvas.dispatchEvent(new KeyboardEvent('keyup', { code: 'Enter', key: 'Enter', bubbles: true }));
  });
  await ready(page);
  expect((await diagnostic(page)).snapshot).toEqual(before);

  await page.keyboard.down('Enter');
  try {
    await expect.poll(async () => (await diagnostic(page)).snapshot.lastSeq).not.toBe(before.lastSeq);
  } finally {
    await page.keyboard.up('Enter');
  }
  await ready(page);
  expect(errors).toEqual([]);
});

test('N1 dialogue ignores a mouse release followed by a wheel record in the same poll', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-event-dialogue');
  const canvas = page.locator('#game-canvas');
  const bounds = (await canvas.boundingBox())!;
  await page.mouse.move(bounds.x + 20, bounds.y + 80);
  await ready(page);
  const sequence = (await diagnostic(page)).snapshot.lastSeq;
  await canvas.evaluate(target => {
    const bounds = target.getBoundingClientRect();
    target.dispatchEvent(new PointerEvent('pointerup', {
      clientX: bounds.x + 20, clientY: bounds.y + 80,
      pointerType: 'mouse', pointerId: 1, button: 0, buttons: 0, bubbles: true,
    }));
    target.dispatchEvent(new WheelEvent('wheel', {deltaY: 15, bubbles: true}));
  });
  await ready(page);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(sequence);
  await page.mouse.click(bounds.x + 20, bounds.y + 80);
  await expect.poll(async () => (await diagnostic(page)).snapshot.lastSeq).toBe(Number(sequence) + 1);
  expect(errors).toEqual([]);
});

test('N1 portrait slide delivers its last Enter press to the first dialogue poll once', async ({ page }) => {
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-event-dialogue');
  await control(page, '继续对话');
  const step = async () => {
    await page.evaluate(() => window.__virtualLifeBevy!.input!({frameMs:1000}));
    await ready(page);
  };
  const atLastSlideFrame = async () => {
    const {presentation} = await inspectState(page);
    const cue = presentation.runtime.sequence?.cues[0];
    return cue?.kind === 'portraits' && cue.frame + 1 === cue.data.frames;
  };
  for (let i = 0; i < 86 && !await atLastSlideFrame(); i++) await step();
  expect(await atLastSlideFrame()).toBe(true);
  const before = (await inspectState(page)).state;
  expect(before.pending.dialogueId).toBe(13069);
  expect((await diagnostic(page)).controls.some(c => c.id === 'event-continue' && c.enabled)).toBe(false);

  await page.keyboard.down('Enter');
  try {
    await ready(page);
    expect((await inspectState(page)).state).toEqual(before);
    await step();
    const after = (await inspectState(page)).state;
    expect(after.pending.dialogueId).toBe(13070);
    expect(after.lastSeq).toBe(before.lastSeq + 1);
    expect(after.rng).toEqual(before.rng);
    await step();
    expect((await inspectState(page)).state).toEqual(after);
  } finally {
    await page.keyboard.up('Enter');
  }
  expect(errors).toEqual([]);
});

for (const [method, elapsed] of [['Enter', 1], ['mouse release', 1], ['Enter', 251]] as const)
test(`N1 dialogue draws the next text first when ${method} advances it at ${elapsed} ms`, async ({ page }) => {
  await page.setViewportSize({width:640,height:480});
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-event-dialogue');
  await page.locator('#game-canvas').focus();
  await ready(page);
  const current = async () => ((await diagnostic(page)).snapshot.pending as {dialogueId?: number} | null)?.dialogueId;
  const step = async (frameMs: number) => {
    await page.evaluate(frameMs => window.__virtualLifeBevy!.input!({frameMs}), frameMs);
    await page.evaluate(() => new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    await ready(page);
  };
  const advance = async (id: number) => {
    await page.keyboard.down('Enter');
    try { await expect.poll(current).toBe(id); }
    finally { await page.keyboard.up('Enter'); }
    await ready(page);
    for (let count = 0; count < 90; count++) {
      if (!(await inspectState(page)).presentation.runtime.sequence?.cues?.length) return;
      await step(17);
    }
    throw Error('Blocking N1 presentation never cleared');
  };
  expect(await current()).toBe(13068);
  await advance(13069);
  await advance(13070);
  const indicator = async () => (await inspectState(page)).presentation.runtime.animations['event-next'];
  if (!await indicator()) await step(1);
  const base = await indicator();
  expect(base?.frame).toBe(0);
  if (elapsed === 1) await step(250 - base.elapsed_ms);
  await page.mouse.move(20,80);
  await ready(page);
  const before = (await inspectState(page)).state;

  const capture = await page.evaluateHandle(() => {
    const proto = window.__gpuFrames;
    const put = proto.submit;
    const frames: {text:number; indicator:number[]}[] = [];
    const observe = (pixels: Uint8ClampedArray) => {
      let text = 2166136261;
      for (let y=315; y<393; y++) for (let x=207; x<450; x++) {
        const index = (y*640+x)*4;
        text = Math.imul(text^(pixels[index]! | pixels[index+1]!<<8 | pixels[index+2]!<<16),16777619)>>>0;
      }
      const at = (398*640+456)*4;
      return {text,indicator:[...pixels.slice(at,at+3)]};
    };
    const surface = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
    const previous = observe(window.__gpuFrames.read(surface).getImageData(0,0,640,480).data);
    proto.submit = function (image: ImageData, ...args: number[]) {
      if (image.width === 640 && image.height === 480) frames.push(observe(image.data));
      Reflect.apply(put,this,[image,...args]);
    };
    return {frames,previous,stop: () => {proto.submit = put;}};
  });
  await page.locator('#game-canvas').evaluate((canvas,{method,elapsed}) => {
    if (method === 'Enter') canvas.dispatchEvent(new KeyboardEvent('keydown',{code:'Enter',key:'Enter',bubbles:true}));
    else {
      const rect = canvas.getBoundingClientRect();
      canvas.dispatchEvent(new PointerEvent('pointerup',{
        pointerType:'mouse',pointerId:1,button:0,buttons:0,bubbles:true,clientX:rect.x+20,clientY:rect.y+80,
      }));
    }
    window.__virtualLifeBevy!.input!({frameMs:elapsed});
  },{method,elapsed});
  await expect.poll(current).toBe(13071);
  if (method === 'Enter') await page.keyboard.up('Enter');
  await expect.poll(async () => {
    const state = await diagnostic(page);
    return !state.loading && state.controls.some(c => c.id === 'event-continue' && c.enabled);
  }).toBe(true);
  await ready(page);
  const observed = await capture.evaluate(({frames,previous,stop}) => {stop();return {frames,previous};});
  await capture.dispose();
  expect(observed.previous.indicator).toEqual([255,255,255]);
  const successor = observed.frames[0];
  expect(successor?.text).not.toBe(observed.previous.text);
  expect(successor?.indicator).toEqual([255,255,255]);
  const after = (await inspectState(page)).state;
  expect(after.lastSeq).toBe(before.lastSeq+1);
  expect(after.rng).toEqual(before.rng);
  expect((await indicator())?.frame).toBe(0);
  await step(250);
  expect((await indicator())?.frame).toBe(0);
  await step(1);
  await expect.poll(async () => (await indicator())?.frame).toBe(1);
  expect(errors).toEqual([]);
});

test('N1 choice uses keyboard presses, sampled mouse Y and a full-canvas release', async ({ page }, info) => {
  await page.setViewportSize({ width: 640, height: 480 });
  const id = 'activity-event-n1-choice';
  const entries = JSON.parse(readFileSync('output/bevy-scenarios/manifest.json', 'utf8')).scenarios as {id:string;source:string}[];
  expect(entries.find(v => v.id === id)?.source).toMatch(/^output\/life-probes\//);
  const envelope = JSON.parse(readFileSync(scenario(id), 'utf8')) as {payload:string};
  const original = JSON.parse(envelope.payload).state.pending as {kind:string;options:Option[]};
  expect(original.kind).toBe('choice');
  expect(original.options).toHaveLength(2);
  expect(original.options.every(v => Number.isInteger(v.nodeId))).toBe(true);
  const sign = (index: number) => `确定选择：${original.options[index]!.text}`;
  const focus = async () => {
    await page.locator('#game-canvas').focus();
    await page.mouse.move(20, 5);
    await ready(page);
    await expect.poll(() => selected(page)).toBe(sign(0));
  };
  const key = async (name: string, option: number) => {
    await page.keyboard.down(name);
    try {
      await expect.poll(() => selected(page)).toBe(sign(option));
    } finally {
      await page.keyboard.up(name);
    }
    await ready(page);
    expect(await selected(page)).toBe(sign(option));
  };

  const errors = await open(page);
  await freeze(page);
  await importScenario(page, id);
  await focus();
  expect((await snapshot(page)).pending?.options).toEqual(original.options);
  await key('ArrowUp', 1);
  await key('ArrowDown', 0);
  await page.mouse.move(20, 100);
  await expect.poll(() => selected(page)).toBe(sign(1));
  await page.mouse.move(20, 330);
  await ready(page);
  expect(await selected(page)).toBe(sign(1));
  const canvas = page.locator('#game-canvas');
  const beforeHorizontal = png(await canvas.screenshot());
  // At y330, a hit test over option 0 would change the selection.
  await page.mouse.move(230, 330);
  await page.mouse.wheel(0, -100);
  await ready(page);
  expect(await selected(page)).toBe(sign(1));
  expect(differingPixels(beforeHorizontal, png(await canvas.screenshot()))).toBe(0);
  await page.mouse.move(20, 329);
  await expect.poll(() => selected(page)).toBe(sign(0));
  await page.mouse.move(20, 100);
  await ready(page);
  expect(await selected(page)).toBe(sign(0));
  await key('ArrowDown', 1);
  await page.screenshot({ path: info.outputPath('n1-choice-selected.png') });
  const sequence = (await diagnostic(page)).snapshot.lastSeq;
  await page.keyboard.down('Enter');
  try {
    await expect.poll(async () => (await diagnostic(page)).snapshot.lastSeq).toBe(Number(sequence) + 1);
  } finally {
    await page.keyboard.up('Enter');
  }
  await ready(page);
  const keyboard = (await diagnostic(page)).snapshot;

  await importScenario(page, id);
  await focus();
  await page.mouse.move(20, 100);
  await expect.poll(() => selected(page)).toBe(sign(1));
  await page.mouse.down();
  await ready(page);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(sequence);
  await page.mouse.up();
  await expect.poll(async () => (await diagnostic(page)).snapshot).toEqual(keyboard);
  await ready(page);
  expect(errors).toEqual([]);
});

test('N1 choice samples vertical motion through a wide viewport margin', async ({ page }) => {
  await page.setViewportSize({ width: 960, height: 480 });
  const errors = await open(page);
  await freeze(page);
  await importScenario(page, 'activity-event-n1-choice');
  await page.locator('#game-canvas').focus();
  const initial = await diagnostic(page);
  const options = (initial.snapshot as unknown as EventSnapshot).pending!.options!;
  const label = (index: number) => `确定选择：${options[index]!.text}`;
  await page.mouse.move(410, 180);
  await ready(page);
  expect(await selected(page)).toBe(label(0));

  await page.mouse.move(80, 280);
  await expect.poll(() => selected(page)).toBe(label(1));
  await page.mouse.click(80, 280);
  await ready(page);
  expect((await diagnostic(page)).snapshot.lastSeq).toBe(initial.snapshot.lastSeq);

  await page.locator('#game-canvas').focus();
  await page.mouse.move(240, 200);
  await expect.poll(() => selected(page)).toBe(label(0));
  await page.keyboard.down('Enter');
  try {
    await expect.poll(async () => (await snapshot(page)).pending?.kind).toBe('dialogue');
  } finally {
    await page.keyboard.up('Enter');
  }
  const result = await inspectState(page);
  expect(result.state.lastSeq).toBe(Number(initial.snapshot.lastSeq) + 1);
  expect(result.state.pending.dialogueId).toBe(13080);
  expect(errors).toEqual([]);
});

test.describe('touch', () => {
  test.use({ hasTouch: true, viewport: { width: 640, height: 480 } });
  test('N1 choice still accepts a touch on an option row', async ({ page }) => {
    const errors = await open(page);
    await freeze(page);
    await importScenario(page, 'activity-event-n1-choice');
    const before = await diagnostic(page);
    const second = before.controls.find(control => control.id === 'choice-1')!;
    const canvas = await page.locator('#game-canvas').boundingBox();
    expect(canvas).not.toBeNull();
    await page.touchscreen.tap(canvas!.x + second.bounds.x + 5, canvas!.y + second.bounds.y + 5);
    await expect.poll(async () => (await diagnostic(page)).snapshot.lastSeq).toBe(Number(before.snapshot.lastSeq) + 1);
    await ready(page);
    expect(errors).toEqual([]);
  });
});

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/browser/gpu-probe.js"}); });
