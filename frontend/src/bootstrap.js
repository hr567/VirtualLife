import { entryStyle, installAudioContextTracking, SaveStorage, downloadSave, SAVE_SLOTS } from './platform.js';
import { startNotifications } from './notifications.js';

const status = /** @type {HTMLElement} */ (document.querySelector('#boot-status'));
const canvas = /** @type {HTMLCanvasElement} */ (document.querySelector('#game-canvas'));
const graphicsStyle = entryStyle(location.pathname, import.meta.env.BASE_URL);
Object.assign(canvas.dataset, { graphicsStyle, requestedStyle: graphicsStyle, graphicsStatus: 'loading' });
installAudioContextTracking();
const stopNotifications = startNotifications(document.querySelector('#notification'));
let failed = false;
function showFailure(error) {
  if (failed) return;
  failed = true;
  stopNotifications();
  status.replaceChildren(); status.hidden = false;
  const message = document.createElement('p');
  message.textContent = error instanceof Error ? error.message : String(error);
  const reload = document.createElement('button'); reload.textContent = '重新加载';
  reload.addEventListener('click', () => location.reload());
  const backup = document.createElement('button'); backup.textContent = '导出本版本存档';
  const slots = document.createElement('select'); slots.setAttribute('aria-label', '导出存档槽位');
  for (const [index, slot] of SAVE_SLOTS.entries()) {
    const option = document.createElement('option'); option.value = slot;
    option.textContent = `槽位 ${index + 1}`;
    slots.append(option);
  }
  const hint = document.createElement('p'); hint.textContent = '可恢复至最近一次成功保存的记录，未保存的进度无法恢复。';
  backup.addEventListener('click', async () => {
    try {
      const storage = await SaveStorage.open();
      const record = await storage.load(slots.value);
      if (!record) throw new Error('尚无本版本存档。');
      downloadSave(record);
    } catch (error) { message.textContent = error.message; }
  });
  status.append(message, hint, reload, slots, backup);
  canvas.inert = true;
  reload.focus();
  void SaveStorage.open().then(async storage => {
    const { slots: summaries } = await storage.list();
    for (const [index, summary] of summaries.entries()) {
      slots.options[index].textContent += summary.valid ? ` · ${summary.name || '已保存'}` : summary.occupied ? ' · 无法读取' : ' · 空';
    }
    slots.value = summaries.find(summary => summary.valid)?.slot ?? 'native-0';
  }).catch(() => {});
}
window.addEventListener('virtual-life-fatal', event => showFailure(event.detail));
window.addEventListener('virtual-life-startup-error', event => showFailure(event.detail));
window.addEventListener('error', event => { if (event.error) showFailure(event.error); });
document.addEventListener('keydown', event => {
  if (!failed && (event.target === canvas || event.target === document.body) &&
      !event.ctrlKey && !event.altKey && !event.metaKey &&
      ['ArrowUp','ArrowDown','ArrowLeft','ArrowRight','Space','Backspace'].includes(event.code)) event.preventDefault();
});
canvas.addEventListener('contextmenu', event => event.preventDefault());
try {
  if (!window.isSecureContext) throw new Error('请通过 HTTPS 或 localhost 打开游戏。');
  if(!navigator.gpu || !(await navigator.gpu.requestAdapter())) throw new Error('无法使用 WebGPU。请更新浏览器和显卡驱动并开启硬件加速。您仍可导出已有存档。');
  canvas.dataset.renderer = 'webgpu';
  // The wasm start function creates the sole Bevy application and event loop.
  // wasm-bindgen captures the AudioContext constructor when its module loads.
  // Import after installing the gesture gate so CPAL uses the tracked context.
  const { default: init } = await import('./wasm/virtual_life_web.js');
  await init();
  if (!failed) canvas.focus();
  if ('serviceWorker' in navigator) {
    navigator.serviceWorker.register(`${import.meta.env.BASE_URL}sw.js`, { scope: import.meta.env.BASE_URL }).catch(error => console.warn('离线缓存未启用：', error.message));
  }
} catch (error) {
  showFailure(error);
  console.error(error);
}
