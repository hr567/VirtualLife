// Original disc screenshots and recorded input vectors use one 640x480
// coordinate system. Select this projection explicitly for those comparisons.
// Normal browser tests (including the responsive matrix) use the shipping UI.
import { test as base, type Page } from '@playwright/test';
export * from '@playwright/test';

export async function useReferenceProjection(page: Page) {
  await page.addInitScript(() => {
    const observer = new MutationObserver(() => {
      const canvas = document.querySelector<HTMLCanvasElement>('#game-canvas');
      if (!canvas) return;
      observer.disconnect();
      canvas.dataset.projection = 'reference';
      Object.assign(canvas.parentElement!.style, {
        width: 'min(100vw, 100dvh * 4 / 3)', height: 'min(100dvh, 100vw * 3 / 4)',
      });
      Object.assign(document.body.style, { display: 'grid', placeItems: 'center' });
    });
    observer.observe(document, { childList: true, subtree: true });
  });
}
export const test = base.extend({
  page: async ({ page }, use) => {
    await useReferenceProjection(page);
    await use(page);
  }
});
