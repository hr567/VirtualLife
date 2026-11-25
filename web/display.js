/** Presents Bevy's original 640x480 RGBA buffer; no game drawing rules live here. */
let presenter;
export function refreshCanvas2d() {
  presenter?.refreshDensity();
}
function canvasPresenter() {
  if (!presenter) {
    const canvas = document.querySelector('#game-canvas');
    const context = canvas?.getContext('2d', { alpha: false });
    if (!context) throw new Error('无法创建 Canvas 2D 显示设备。');
    const source = document.createElement('canvas');
    source.width = 640; source.height = 480;
    const sourceContext = source.getContext('2d', { alpha: false });
    if (!sourceContext) throw new Error('无法创建原版画面缓冲。');
    let cssWidth = 640, cssHeight = 480, density = devicePixelRatio;
    const redraw = () => {
      context.imageSmoothingEnabled = false;
      context.fillStyle = '#000'; context.fillRect(0, 0, canvas.width, canvas.height);
      const scale = Math.min(cssWidth / 640, cssHeight / 480);
      // Project CSS geometry into the integer backing store on each axis.
      // This keeps fractional CSS sizes aligned with the physical input grid.
      const x = canvas.width / cssWidth, y = canvas.height / cssHeight;
      if (scale > 0) context.drawImage(source, (cssWidth - 640 * scale) / 2 * x,
        (cssHeight - 480 * scale) / 2 * y, 640 * scale * x, 480 * scale * y);
    };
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
      redraw();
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
    presenter = { sourceContext, redraw, observer, resizeObserver, refreshDensity };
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
  const { sourceContext, redraw } = canvasPresenter();
  sourceContext.putImageData(frameImage(bytes), 0, 0);
  redraw();
}

export function presentMosaic2d(bytes, tiles) {
  const { sourceContext, redraw } = canvasPresenter();
  const back = frameImage(bytes);
  // Update the retained surface in copy order, without adding waits between tiles.
  for (const tile of tiles) {
    const x = (tile % 40) * 16, y = Math.floor(tile / 40) * 16;
    sourceContext.putImageData(back, 0, 0, x, y, 16, 16);
  }
  redraw();
}

export function presentPalette2d(x, y, width, height, indices, palettes) {
  const { sourceContext, redraw } = canvasPresenter();
  const image = new ImageData(width, height);
  const rgba = image.data;
  const paletteBytes = 256 * 4;
  // The original writes the palette repeatedly to the same front surface
  // in one call. Update the sprite region without adding a timer or a flip.
  for (let offset = 0; offset < palettes.length; offset += paletteBytes) {
    for (let pixel = 0; pixel < indices.length; pixel++) {
      const source = offset + indices[pixel] * 4;
      const target = pixel * 4;
      rgba[target] = palettes[source];
      rgba[target + 1] = palettes[source + 1];
      rgba[target + 2] = palettes[source + 2];
      rgba[target + 3] = palettes[source + 3];
    }
    sourceContext.putImageData(image, x, y);
    redraw();
  }
}

const darkenedChannel = Uint8Array.from({ length: 256 }, (_, value) => value >= 6 ? value - 3 : 0);

export function presentDarken2d(bytes, protectedPixels, writes) {
  const { sourceContext, redraw } = canvasPresenter();
  const image = frameImage(new Uint8ClampedArray(bytes));
  const rgba = image.data;
  for (let write = 0; write < writes; write++) {
    for (let pixel = 0; pixel < protectedPixels.length; pixel++) {
      if (protectedPixels[pixel]) continue;
      const offset = pixel * 4;
      rgba[offset] = darkenedChannel[rgba[offset]];
      rgba[offset + 1] = darkenedChannel[rgba[offset + 1]];
      rgba[offset + 2] = darkenedChannel[rgba[offset + 2]];
    }
    sourceContext.putImageData(image, 0, 0);
    redraw();
  }
}
