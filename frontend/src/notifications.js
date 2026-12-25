// Startup begins before WASM loads. The first ready scene ends that same wait.
export function startNotifications(element) {
  const listeners = new AbortController();
  let delay, expiry;
  let storageVisible = false;

  function hide() {
    clearTimeout(expiry);
    element.hidden = true;
    element.textContent = '';
    storageVisible = false;
  }

  function show(message, duration) {
    clearTimeout(expiry);
    element.textContent = message;
    element.style.setProperty('--duration', duration + 'ms');
    // A storage warning can replace a visible load notice mid-animation.
    if (!element.hidden) {
      for (const animation of element.getAnimations()) animation.currentTime = 0;
    }
    element.hidden = false;
    expiry = setTimeout(hide, duration);
  }

  function waitFor(message) {
    delay = setTimeout(() => {
      if (!storageVisible) show(message, 2000);
    }, 1000);
  }

  waitFor('正在载入游戏引擎…');
  window.addEventListener('virtual-life-loading', event => {
    clearTimeout(delay);
    if (event.detail) waitFor('正在准备下一幕…');
    else if (!storageVisible) hide();
  }, { signal: listeners.signal });
  window.addEventListener('virtual-life-storage', event => {
    if (event.detail) {
      storageVisible = true;
      show('本地存档暂不可用，请在存档页重试。', 3000);
    } else if (storageVisible) hide();
  }, { signal: listeners.signal });

  return () => {
    listeners.abort();
    clearTimeout(delay);
    hide();
  };
}
