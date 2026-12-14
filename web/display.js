/** The sole visible canvas remains the input target regardless of style. */
import { createGraphics } from '#graphics';
let presenter;
export function refreshCanvas2d() {
  presenter?.refreshDensity();
}
function canvasPresenter() {
  if (!presenter) {
    const canvas = /** @type {HTMLCanvasElement} */ (document.querySelector('#game-canvas'));
    const context = canvas?.getContext('2d', { alpha: false });
    if (!context) throw new Error('无法创建 Canvas 2D 显示设备。');
    const source = document.createElement('canvas');
    source.width = 640; source.height = 480;
    const sourceContext = source.getContext('2d', { alpha: false });
    if (!sourceContext) throw new Error('无法创建原版画面缓冲。');
    let visible = source;
    let cssWidth = 640, cssHeight = 480, density = devicePixelRatio;
    const redraw = () => {
      context.imageSmoothingEnabled = visible !== source && visible.width > canvas.width;
      context.fillStyle = '#000'; context.fillRect(0, 0, canvas.width, canvas.height);
      const scale = Math.min(cssWidth / 640, cssHeight / 480);
      // Project CSS geometry into the integer backing store on each axis.
      // This keeps fractional CSS sizes aligned with the physical input grid.
      const x = canvas.width / cssWidth, y = canvas.height / cssHeight;
      if (scale > 0) context.drawImage(visible, (cssWidth - 640 * scale) / 2 * x,
        (cssHeight - 480 * scale) / 2 * y, 640 * scale * x, 480 * scale * y);
    };
    const graphics = createGraphics(canvas, source, frame => { visible = frame; redraw(); });
    const resize = () => {
      const bounds = canvas.getBoundingClientRect();
      if (bounds.width <= 0 || bounds.height <= 0) return;
      cssWidth = bounds.width; cssHeight = bounds.height;
      density = devicePixelRatio;
      // Chrome's emulated DPR can disagree with devicePixelContentBoxSize.
      // Use the same logical rectangle and DPR as the browser's input events.
      const width = Math.max(1, Math.round(bounds.width * devicePixelRatio));
      const height = Math.max(1, Math.round(bounds.height * devicePixelRatio));
      if (canvas.width !== width) canvas.width = width;
      if (canvas.height !== height) canvas.height = height;
      if (!graphics.resize()) redraw();
    };
    // Winit reports physical window sizes; this presenter owns the canvas
    // backing store and redraws the retained pixels when its dimensions change.
    const resizeObserver = new ResizeObserver(resize);
    try { resizeObserver.observe(canvas, { box: 'device-pixel-content-box' }); }
    catch { resizeObserver.observe(canvas); }
    const observer = new MutationObserver(redraw);
    observer.observe(canvas, { attributes: true, attributeFilter: ['width', 'height'] });
    // The existing Bevy display step checks DPR even when pixels are unchanged.
    // Query layout only after a change; some browsers omit resize notifications.
    const refreshDensity = () => { if (density !== devicePixelRatio) resize(); };
    presenter = { sourceContext, graphics, observer, resizeObserver, refreshDensity };
    resize();
  }
  refreshCanvas2d();
  return presenter;
}
function frameImage(bytes) {
  if (bytes.byteLength !== 640 * 480 * 4) throw new Error('原版画面缓冲尺寸错误。');
  const rgba = new Uint8ClampedArray(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  return new ImageData(rgba, 640, 480);
}

export function presentCanvas2d(bytes) {
  const { sourceContext, graphics } = canvasPresenter();
  sourceContext.putImageData(frameImage(bytes), 0, 0);
  graphics.original();
}

export function presentStyled(bytes, style, descriptors, pixels) {
  const { sourceContext, graphics } = canvasPresenter();
  sourceContext.putImageData(frameImage(bytes), 0, 0);
  // The slices passed in by wasm-bindgen expire on return.
  graphics.present(style, descriptors, pixels);
}
