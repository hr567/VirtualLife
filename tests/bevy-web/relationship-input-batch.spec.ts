// The original 004597a0 poll replaces one keyboard buffer; 00459b60 reads
// only its final event. 00438dee..00438f22 can advance one question per poll.
// Dispatch DOM keyboard events synchronously to exercise the production
// winit -> Bevy KeyboardInput path with one batch. These events are synthetic
// (isTrusted=false), not test-bridge keys or direct domain commands.
import { expect, test, type Page } from '@playwright/test';
import { control, diagnostic, freeze, importScenario, inspectState, open, ready } from './helpers';

test.use({ viewport: { width: 640, height: 480 } });

interface KeyEvent { code: string; key: string; down: boolean }
const down = (code: string, key: string): KeyEvent => ({ code, key, down: true });
const up = (code: string, key: string): KeyEvent => ({ code, key, down: false });

async function firstQuestion(page: Page): Promise<void> {
  await importScenario(page, 'relationship');
  await control(page, '结识新朋友');
  await expect.poll(async () => (await inspectState(page)).state.pending.state.phase).toBe('meet');
  await ready(page);
  const candidate = (await diagnostic(page)).controls.find(control => control.id === 'relationship-offer-0' && control.enabled);
  expect(candidate).toBeDefined();
  const canvas = (await page.locator('#game-canvas').boundingBox())!;
  await page.mouse.move(canvas.x + candidate!.bounds.x + candidate!.bounds.width / 2,
    canvas.y + candidate!.bounds.y + candidate!.bounds.height / 2);
  await ready(page);
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 1 }));
  await expect.poll(async () => (await inspectState(page)).state.pending.state.hoveredOffer).toBe(0);
  await control(page, '选择第 1 位人物');
  await expect.poll(async () => (await inspectState(page)).state.pending.state.phase).toBe('question');
  await ready(page);
  await page.locator('#game-canvas').focus();
  await ready(page);
  expect((await inspectState(page)).state.pending.state.questionIndex).toBe(0);
}

test('a relationship answer release on the shared edge checks both rows in order', async ({ page }) => {
  const errors = await open(page); await freeze(page); await firstQuestion(page);
  await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
  await ready(page);
  const before = await inspectState(page);
  expect(before.presentation.profile._relationshipAnswer ?? 0).toBe(0);
  const controls = (await diagnostic(page)).controls;
  const a = controls.find(control => control.id === 'relationship-answer-0')!;
  const b = controls.find(control => control.id === 'relationship-answer-1')!;
  expect(a.bounds.y + a.bounds.height).toBe(b.bounds.y);
  await page.mouse.move(312, b.bounds.y);
  await ready(page);
  await page.mouse.down(); await ready(page);
  const prompts = await page.evaluateHandle(() => {
    const context = window.__gpuFrames.read(document.querySelector<HTMLCanvasElement>('#game-canvas')!);
    const hashPrompt = (image: ImageData) => {
      let hash = 2166136261;
      for (let y = 371; y < 403; y++) {
        for (let x = 112 * 4; x < 522 * 4; x++) {
          hash = Math.imul(hash ^ image.data[y * 640 * 4 + x]!, 16777619);
        }
      }
      return hash >>> 0;
    };
    const proto = window.__gpuFrames;
    const put = proto.submit;
    const initial = hashPrompt(context.getImageData(0, 0, 640, 480));
    let first: number | undefined;
    proto.submit = function (image, ...args: number[]) {
      if (image.width === 640 && image.height === 480) first ??= hashPrompt(image);
      Reflect.apply(put, this, [image, ...args]);
    };
    return { initial, first: () => first, current: () => hashPrompt(context.getImageData(0, 0, 640, 480)),
      stop: () => { proto.submit = put; } };
  });
  try {
    await page.mouse.up(); await ready(page);
    const submitted = await prompts.evaluate(trace => ({
      initial: trace.initial, first: trace.first(), current: trace.current(),
    }));
    expect(submitted.current).not.toBe(submitted.initial);
    expect(submitted.first).toBe(submitted.current);
  } finally {
    await prompts.evaluate(trace => trace.stop());
    await prompts.dispose();
  }
  const after = await inspectState(page);
  expect(after.state.pending.state.questionIndex).toBe(1);
  expect(after.state.pending.state.correct).toBe(Number(before.state.pending.state.answerPositions[0] === 0));
  expect(after.state.lastSeq).toBe(before.state.lastSeq + 1);
  expect(after.state.rng).toEqual(before.state.rng);
  expect(errors).toEqual([]);
});

const cases: Array<{ name: string; events: KeyEvent[]; answer: number | null; selection?: number }> = [
  { name: 'single B press reaches the production keyboard reader', events: [down('KeyB', 'b')], answer: 1 },
  { name: 'A then B in one batch answers only the first question with B', events: [down('KeyA', 'a'), down('KeyB', 'b')], answer: 1 },
  { name: 'a final release hides an earlier A press in the same batch', events: [down('KeyA', 'a'), up('KeyA', 'a')], answer: null },
  { name: 'an unrelated final key hides an earlier A press in the same batch', events: [down('KeyA', 'a'), down('KeyZ', 'z')], answer: null },
  { name: 'a final Down changes selection without submitting an earlier A', events: [down('KeyA', 'a'), down('ArrowDown', 'ArrowDown')], answer: null, selection: 1 },
];

for (const row of cases) {
  test(`relationship keyboard batch: ${row.name}`, async ({ page }, info) => {
    const errors = await open(page); await freeze(page); await firstQuestion(page);
    const before = await inspectState(page);
    const events = await page.evaluate(events => {
      const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
      const observed: Array<{ type: string; code: string; key: string; isTrusted: boolean; sequence: unknown }> = [];
      const observe = (event: Event) => {
        const key = event as KeyboardEvent;
        observed.push({ type: key.type, code: key.code, key: key.key, isTrusted: key.isTrusted,
          sequence: window.__virtualLifeBevy!.diagnostics.snapshot.lastSeq });
      };
      canvas.addEventListener('keydown', observe, { capture: true });
      canvas.addEventListener('keyup', observe, { capture: true });
      // A single JS task cannot interleave a requestAnimationFrame/PreUpdate.
      for (const event of events) canvas.dispatchEvent(new KeyboardEvent(event.down ? 'keydown' : 'keyup', {
        code: event.code, key: event.key, bubbles: true, cancelable: true, composed: true, repeat: false,
      }));
      canvas.removeEventListener('keydown', observe, { capture: true });
      canvas.removeEventListener('keyup', observe, { capture: true });
      return observed;
    }, row.events);
    await ready(page);
    const after = await inspectState(page);
    await info.attach('relationship-keyboard-batch.json', {
      body: JSON.stringify({ events, expectedAnswer: row.answer, before: before.state, after: after.state,
        selectedBefore: before.presentation.profile._relationshipAnswer,
        selectedAfter: after.presentation.profile._relationshipAnswer }),
      contentType: 'application/json',
    });
    expect(events.map(event => event.sequence)).toEqual(row.events.map(() => before.state.lastSeq));
    expect(events.map(event => event.code)).toEqual(row.events.map(event => event.code));
    if (row.answer === null) {
      expect(after.state).toEqual(before.state);
      expect(after.presentation.profile._relationshipAnswer ?? 0).toBe(row.selection ?? 0);
    } else {
      expect(after.state.lastSeq).toBe(before.state.lastSeq + 1);
      expect(after.state.pending.state.phase).toBe('question');
      expect(after.state.pending.state.questionIndex).toBe(1);
      expect(after.state.pending.state.correct).toBe(Number(before.state.pending.state.answerPositions[0] === row.answer));
      expect(after.state.stats.money).toBe(before.state.stats.money);
      expect(after.state.rng).toEqual(before.state.rng);
      expect(after.state.pending.state.state.contacts).toEqual(before.state.pending.state.state.contacts);
    }
    expect(errors).toEqual([]);
    await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  });
}

type MouseEdge = { mouse: 'down' | 'up' };
type MixedEvent = KeyEvent | MouseEdge;
const click: MixedEvent[] = [{ mouse: 'down' }, { mouse: 'up' }];
const pointerCases: Array<{ name: string; selected: number; events: MixedEvent[]; answer: number; splitAfter?: number }> = [
  { name: 'one selected-row release reaches the production pointer reader', selected: 1, events: click, answer: 1 },
  { name: 'two releases on a selected row submit only the first question', selected: 1, events: [...click, ...click], answer: 1 },
  { name: 'two releases on an unselected row submit it in the same poll', selected: 0, events: [...click, ...click], answer: 1 },
  { name: 'a second press in the first poll still allows the next release to submit', selected: 0, events: [...click, ...click], answer: 1, splitAfter: 3 },
  { name: 'a selected correct row overrides a simultaneous wrong key', selected: 1, events: [down('KeyA', 'a'), ...click], answer: 1 },
  { name: 'mouse priority also holds when its DOM events precede the wrong key', selected: 1, events: [...click, down('KeyA', 'a')], answer: 1 },
  { name: 'navigation then the matching row release submits after keyboard selection', selected: 0, events: [down('ArrowDown', 'ArrowDown'), ...click], answer: 1 },
  { name: 'an unselected row release preserves the simultaneous keyboard answer', selected: 0, events: [down('KeyA', 'a'), ...click], answer: 0 },
];

for (const row of pointerCases) {
  test(`relationship pointer batch: ${row.name}`, async ({ page }, info) => {
    const errors = await open(page); await freeze(page); await firstQuestion(page);
    // Expire earlier releases before selecting the row for this batch.
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
    await ready(page);
    const initial = await inspectState(page);
    const target = initial.state.pending.state.answerPositions[0] as number;
    const other = (target + 1) % 3;
    const navigation = row.events.some(event => 'code' in event && event.code === 'ArrowDown');
    const selection = row.selected ? target : navigation ? (target > 0 ? target - 1 : 1) : other;
    const expectedAnswer = row.answer === 1 ? target : other;
    const inputs = row.events.map(event => {
      if ('mouse' in event) return event;
      if (event.code === 'ArrowDown') return down(target > 0 ? 'ArrowDown' : 'ArrowUp', target > 0 ? 'ArrowDown' : 'ArrowUp');
      return down(['KeyA', 'KeyB', 'KeyC'][other]!, ['a', 'b', 'c'][other]!);
    });
    const controls = (await diagnostic(page)).controls;
    const answer = controls.find(control => control.id === `relationship-answer-${target}` && control.enabled)!;
    expect(answer).toBeDefined();
    if (selection !== 0) await control(page, controls.find(control => control.id === `relationship-answer-${selection}`)!.label);
    expect((await inspectState(page)).presentation.profile._relationshipAnswer ?? 0).toBe(selection);
    // Expire earlier releases from setup, so this batch alone owns its clicks.
    await page.evaluate(() => window.__virtualLifeBevy!.input!({ frameMs: 600 }));
    await ready(page);
    expect((await inspectState(page)).presentation.profile._relationshipAnswer ?? 0).toBe(selection);
    const canvas = (await page.locator('#game-canvas').boundingBox())!;
    const point = { x: canvas.x + answer.bounds.x + 200, y: canvas.y + answer.bounds.y + 8 };
    await page.mouse.move(point.x, point.y); await ready(page);
    const before = await inspectState(page);
    const events = await page.evaluate(async ({ events, point, splitAfter }) => {
      const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas')!;
      const observed: Array<{ type: string; code?: string; button?: number; isTrusted: boolean; sequence: unknown }> = [];
      const observe = (event: Event) => observed.push({ type: event.type,
        code: event instanceof KeyboardEvent ? event.code : undefined,
        button: event instanceof PointerEvent ? event.button : undefined,
        isTrusted: event.isTrusted, sequence: window.__virtualLifeBevy!.diagnostics.snapshot.lastSeq });
      const types = ['keydown', 'keyup', 'pointerdown', 'pointerup'];
      for (const type of types) canvas.addEventListener(type, observe, { capture: true });
      // winit's web backend registers pointerdown/up, not mousedown/up.
      // Both DOM event families are synthetic and share this single JS task.
      for (const [index, event] of events.entries()) {
        if ('mouse' in event) canvas.dispatchEvent(new PointerEvent(`pointer${event.mouse}`, {
          pointerId: 1, pointerType: 'mouse', isPrimary: true, button: 0,
          buttons: event.mouse === 'down' ? 1 : 0, clientX: point.x, clientY: point.y,
          bubbles: true, cancelable: true, composed: true,
        }));
        else canvas.dispatchEvent(new KeyboardEvent(event.down ? 'keydown' : 'keyup', {
          code: event.code, key: event.key, bubbles: true, cancelable: true, composed: true, repeat: false,
        }));
        if (index + 1 === splitAfter) {
          await new Promise(resolve => requestAnimationFrame(() => requestAnimationFrame(resolve)));
        }
      }
      for (const type of types) canvas.removeEventListener(type, observe, { capture: true });
      return observed;
    }, { events: inputs, point, splitAfter: row.splitAfter });
    await ready(page);
    const after = await inspectState(page);
    await info.attach('relationship-pointer-batch.json', {
      body: JSON.stringify({ events, expectedAnswer, before: before.state, after: after.state,
        selectedBefore: before.presentation.profile._relationshipAnswer,
        selectedAfter: after.presentation.profile._relationshipAnswer }),
      contentType: 'application/json',
    });
    expect(events).toHaveLength(row.events.length);
    expect(events.map(event => event.sequence)).toEqual(row.events.map(() => before.state.lastSeq));
    expect(after.state.lastSeq).toBe(before.state.lastSeq + 1);
    expect(after.state.pending.state.phase).toBe('question');
    expect(after.state.pending.state.questionIndex).toBe(1);
    expect(after.state.pending.state.correct).toBe(Number(before.state.pending.state.answerPositions[0] === expectedAnswer));
    expect(after.state.stats.money).toBe(before.state.stats.money);
    expect(after.state.rng).toEqual(before.state.rng);
    expect(after.state.pending.state.state.contacts).toEqual(before.state.pending.state.state.contacts);
    expect(errors).toEqual([]);
    await expect(page.locator('#game-canvas')).toHaveAttribute('data-renderer', 'webgpu');
  });
}

test.beforeEach(async ({page}) => { await page.addInitScript({path:"tests/bevy-web/gpu-probe.js"}); });
