// Published URLs stay stable even when their source files have different owners.
import path from 'node:path';
import { cp, readFile } from 'node:fs/promises';

import layout from './layout.json' with { type: 'json' };

export const repository = path.resolve(import.meta.dirname, '../..');
export const assetRoots = [...new Set([layout.default, ...layout.routes.map(route => route.root)])];

export function sourcePath(name) {
  const relative = path.isAbsolute(name) ? path.relative(repository, name).split(path.sep).join('/') : name;
  if (!relative.startsWith('assets/')) return name;
  const file = relative.slice('assets/'.length);
  if (file.split('/').some(part => !part || part === '.' || part === '..' || /[\\:]/.test(part))) {
    throw Error('Invalid asset path: ' + relative);
  }
  const owner = layout.routes.find(route =>
    file.startsWith(route.prefix) && (!route.suffixes || route.suffixes.some(suffix => file.endsWith(suffix))));
  return path.resolve(repository, owner?.root ?? layout.default, file);
}

// CI jobs restore LFS bytes from the verified site instead of downloading them again.
export async function restoreObjects(site) {
  const manifest = JSON.parse(await readFile(path.join(site, 'assets/manifest.json'), 'utf8'));
  let index = 0;
  await Promise.all(Array.from({ length: 8 }, async () => {
    while (index < manifest.objects.length) {
      const { path: file } = manifest.objects[index++];
      if (!/^assets\/game\/objects\/[a-f0-9]{2}\/[a-f0-9]{64}\.[a-z0-9.]+$/.test(file))
        throw Error('Unexpected object path ' + file);
      await cp(path.join(site, file), sourcePath(file));
    }
  }));
}
if (import.meta.main && process.argv[2] === '--restore') await restoreObjects(process.argv[3]);
