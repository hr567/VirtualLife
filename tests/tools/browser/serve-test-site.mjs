// A dependency-free static server shared by Windows and Linux browser QA.
import { createServer } from 'node:http';
import { createReadStream } from 'node:fs';
import { stat } from 'node:fs/promises';
import path from 'node:path';
const mime = { '.html': 'text/html; charset=utf-8', '.htm': 'text/html; charset=utf-8', '.jpg': 'image/jpeg', '.gif': 'image/gif', '.png': 'image/png', '.js': 'text/javascript; charset=utf-8', '.json': 'application/json', '.wasm': 'application/wasm', '.webm': 'video/webm', '.wav': 'audio/wav' };
export function staticServer(directory, base, { redirectIndex = false } = {}) {
  const root = path.resolve(directory);
  return createServer(async (request, response) => {
    try {
      if (!['GET', 'HEAD'].includes(request.method)) { response.writeHead(405).end(); return; }
      const url = new URL(request.url, 'http://127.0.0.1');
      if (!url.pathname.startsWith(base)) { response.writeHead(404).end(); return; }
      // Workers Static Assets redirects index.html to the directory URL.
      if (redirectIndex && url.pathname === base + 'index.html') {
        response.writeHead(307, { Location: base + url.search }).end();
        return;
      }
      const route = url.pathname.slice(base.length);
      const entry = /^(2dhd|3d)\/?$/.exec(route);
      const relative = entry ? entry[1] + '.html' : decodeURIComponent(route) || 'index.html';
      const file = path.resolve(root, relative);
      if (!file.startsWith(root + path.sep)) { response.writeHead(403).end(); return; }
      const info = await stat(file);
      if (!info.isFile()) { response.writeHead(404).end(); return; }
      response.setHeader('Content-Type', mime[path.extname(file)] ?? 'application/octet-stream');
      response.setHeader('Cache-Control', 'no-cache');
      response.setHeader('Accept-Ranges', 'bytes');
      const range = /^bytes=(\d+)-(\d*)$/.exec(request.headers.range ?? '');
      let start = 0, end = info.size - 1;
      if (range) {
        start = Number(range[1]); end = range[2] ? Number(range[2]) : end;
        if (start > end || end >= info.size) { response.writeHead(416, { 'Content-Range': `bytes */${info.size}` }).end(); return; }
        response.statusCode = 206; response.setHeader('Content-Range', `bytes ${start}-${end}/${info.size}`);
      }
      response.setHeader('Content-Length', end - start + 1);
      if (request.method === 'HEAD') response.end();
      else createReadStream(file, { start, end }).pipe(response);
    } catch { response.writeHead(404).end(); }
  });
}

if (import.meta.main) {
  const port = Number(process.env.PORT ?? 4173);
  const base = '/VirtualLife/';
  staticServer(process.env.TEST_SITE_ROOT ?? 'output/test-site', base)
    .listen(port, '127.0.0.1', () => console.log(`Static test site: http://127.0.0.1:${port}${base}`));
}
