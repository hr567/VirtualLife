import { defineConfig, type Plugin } from 'vite';
import { createReadStream } from 'node:fs';
import { cp, readFile, stat, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { assetRoots, sourcePath } from './tools/resources/resolve.mjs';
import { buildGraphics } from './tools/build/build-graphics.mjs';
const outputDirectory = process.env.VIRTUAL_LIFE_TEST_API === '1' ? (process.env.TEST_SITE_ROOT ?? 'output/test-site') : 'dist';

// Disc objects live outside public/ so binary provenance and LFS tracking remain clear.
function discAssets(): Plugin {
  const contentTypes: Record<string, string> = {
    '.json': 'application/json; charset=utf-8',
    '.htm': 'text/html; charset=gb2312',
    '.gif': 'image/gif',
    '.jpg': 'image/jpeg',
    '.wav': 'audio/wav',
    '.webm': 'video/webm',
  };
  let shell: string[] = [];
  let destination = path.resolve(outputDirectory);
  return {
    name: 'disc-assets',
    async buildStart() { await buildGraphics('.cache/styles'); },
    configResolved(config) { destination = config.build.outDir; },
    configureServer(server) {
      server.middlewares.use(async (req, res, next) => {
        const pathname = new URL(req.url ?? '/', 'http://localhost').pathname;
        const route = pathname.replace(/^\/(VirtualLife\/)?/, '');
        let directory: string;
        let file: string;
        try {
          const relative = decodeURIComponent(route);
          if (relative.startsWith('assets/styles/')) {
            directory = path.resolve('.cache/styles');
            file = path.resolve(directory, relative.slice('assets/styles/'.length));
          } else if (relative.startsWith('manual/')) {
            directory = path.resolve('docs/manual');
            file = path.resolve(directory, relative.slice(7));
          } else if (relative.startsWith('assets/')) {
            file = sourcePath(relative);
            directory = assetRoots.map(root => path.resolve(root)).find(root => file.startsWith(root + path.sep)) ?? '';
          } else return next();
        } catch { res.statusCode = 400; res.end(); return; }
        if (!directory || !file.startsWith(directory + path.sep)) { res.statusCode = 403; res.end(); return; }
        try {
          const info = await stat(file);
          if (!info.isFile()) return next();
          res.setHeader('Content-Length', info.size);
          res.setHeader('Content-Type', contentTypes[path.extname(file).toLowerCase()] ?? 'application/octet-stream');
          createReadStream(file).pipe(res);
        } catch { next(); }
      });
    },
    generateBundle(_options, bundle) {
      shell = Object.keys(bundle);
    },
    async closeBundle() {
      if (!shell.length) return;
      for (const root of assetRoots) await cp(root, path.resolve(destination, 'assets'), { recursive: true });
      await cp('docs/manual', path.resolve(destination, 'manual'), { recursive: true });
      const graphics = JSON.parse(await readFile('.cache/styles/manifest.json', 'utf8'));
      await Promise.all(['manifest.json', ...graphics.objects.map((item: {path:string}) => item.path.slice('assets/styles/'.length))]
        .map(file => cp(path.join('.cache/styles', file), path.resolve(destination, 'assets/styles', file))));
      const worker = await readFile('frontend/public/sw.js', 'utf8');
      const buildHash = createHash('sha256').update(shell.join('\n')).update(worker);
      // The entry filename stays constant when inline CSS or markup changes.
      const entry = await readFile(path.join(destination, 'index.html'));
      buildHash.update(entry);
      // Workers Static Assets serves these files at /2dhd and /3d without a redirect.
      for (const mode of ['2dhd', '3d']) await writeFile(path.join(destination, mode + '.html'), entry);
      const catalogs = ['assets/manifest.json', 'assets/catalog/maps.json', 'assets/catalog/rules.json', 'assets/catalog/events.json', 'assets/catalog/questionnaires.json', 'assets/catalog/glyphs.json', 'assets/catalog/native-ui.json', 'assets/catalog/native-housing.json', 'assets/catalog/native-fortune.json', 'assets/catalog/native-school.json', 'assets/catalog/native-allocation.json', 'assets/catalog/native-profile.json'];
      // Optional art and manual files are cached on demand. Their versions still invalidate the shell.
      buildHash.update(await readFile(path.resolve(destination, 'assets/styles/manifest.json')));
      for (const file of catalogs) buildHash.update(await readFile(path.resolve(destination, file)));
      const manualText = await readFile('docs/manual/provenance.json', 'utf8');
      buildHash.update(manualText);
      const buildId = buildHash.digest('hex').slice(0, 16);
      const initial = shell;
      const files = [...new Set(['index.html', ...initial, ...catalogs])];
      await writeFile(path.join(destination, 'shell-files.json'), JSON.stringify(files));
      await writeFile(path.join(destination, 'sw.js'), worker.replace('__BUILD_ID__', buildId));
    },
  };
}

export default defineConfig({
  root: 'frontend',
  base: process.env.VIRTUAL_LIFE_CLOUDFLARE === '1' ? '/' : '/VirtualLife/',
  plugins: [discAssets()],
  optimizeDeps: { entries: ['index.html'] },
  server: { watch: { ignored: ['**/research/**', '**/target/**', '**/output/**', '**/assets/game/objects/**'] } },
  build: { target: 'es2022', outDir: path.resolve(outputDirectory), emptyOutDir: true },
});
