import { defineConfig, type Plugin } from 'vite';
import { createReadStream } from 'node:fs';
import { cp, readFile, stat, writeFile } from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { buildGraphics } from './tools/build-graphics.mjs';
const outputDirectory = process.env.VIRTUAL_LIFE_TEST_API === '1' ? 'output/test-site' : 'dist';

// Disc objects live outside public/ so binary provenance and LFS tracking remain clear.
function discAssets(): Plugin {
  const root = path.resolve('assets');
  let shell: string[] = [];
  let destination = outputDirectory;
  return {
    name: 'disc-assets',
    async buildStart() { await buildGraphics('.cache/styles'); },
    configResolved(config) { destination = config.build.outDir; },
    configureServer(server) {
      server.middlewares.use(async (req, res, next) => {
        const pathname = new URL(req.url ?? '/', 'http://localhost').pathname;
        const prefix = pathname.startsWith('/VirtualLife/assets/') ? '/VirtualLife/assets/' : '/assets/';
        if (!pathname.startsWith(prefix)) return next();
        let file: string;
        const relative = pathname.slice(prefix.length);
        const directory = relative.startsWith('styles/') ? path.resolve('.cache/styles') : root;
        try { file = path.resolve(directory, decodeURIComponent(directory === root ? relative : relative.slice(7))); }
        catch { res.statusCode = 400; res.end(); return; }
        if (!file.startsWith(directory + path.sep)) { res.statusCode = 403; res.end(); return; }
        try {
          const info = await stat(file);
          if (!info.isFile()) return next();
          res.setHeader('Content-Length', info.size);
          res.setHeader('Content-Type', file.endsWith('.json') ? 'application/json; charset=utf-8' : 'application/octet-stream');
          createReadStream(file).pipe(res);
        } catch { next(); }
      });
    },
    generateBundle(_options, bundle) {
      shell = Object.keys(bundle);
    },
    async closeBundle() {
      await cp(root, path.resolve(destination, 'assets'), { recursive: true });
      const graphics = JSON.parse(await readFile('.cache/styles/manifest.json', 'utf8'));
      await Promise.all(['manifest.json', ...graphics.objects.map((item: {path:string}) => item.path.slice('assets/styles/'.length))]
        .map(file => cp(path.join('.cache/styles', file), path.resolve(destination, 'assets/styles', file))));
      const worker = await readFile('public/sw.js', 'utf8');
      const buildHash = createHash('sha256').update(shell.join('\n')).update(worker);
      // The entry filename stays constant when inline CSS or markup changes.
      buildHash.update(await readFile(path.join(destination, 'index.html')));
      const catalogs = ['assets/manifest.json', 'assets/catalog/maps.json', 'assets/catalog/rules.json', 'assets/catalog/events.json', 'assets/catalog/questionnaires.json', 'assets/catalog/glyphs.json', 'assets/catalog/native-ui.json', 'assets/catalog/native-housing.json', 'assets/catalog/native-fortune.json', 'assets/catalog/native-school.json', 'assets/catalog/native-allocation.json', 'assets/catalog/native-profile.json'];
      catalogs.push('assets/styles/manifest.json');
      for (const file of catalogs) buildHash.update(await readFile(path.resolve(destination, file)));
      const manualText = await readFile('public/manual/provenance.json', 'utf8');
      buildHash.update(manualText);
      const manual = JSON.parse(manualText) as { files: { path: string }[] };
      const manualFiles = ['manual/provenance.json', ...manual.files.map(file => 'manual/' + file.path)];
      const buildId = buildHash.digest('hex').slice(0, 16);
      const initial = shell.filter(file => !file.startsWith('assets/diorama-'));
      const files = [...new Set(['index.html', ...initial, ...catalogs, ...manualFiles])];
      await writeFile(path.join(destination, 'shell-files.json'), JSON.stringify(files));
      await writeFile(path.join(destination, 'sw.js'), worker.replace('__BUILD_ID__', buildId));
    },
  };
}

export default defineConfig({
  base: process.env.VIRTUAL_LIFE_CLOUDFLARE === '1' ? '/' : '/VirtualLife/',
  plugins: [discAssets()],
  optimizeDeps: { entries: ['index.html'] },
  server: { watch: { ignored: ['**/research/**', '**/target/**', '**/output/**', '**/assets/game/objects/**'] } },
  build: { target: 'es2022', outDir: outputDirectory },
});
