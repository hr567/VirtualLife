import * as fs from 'node:fs';
import { sourcePath } from '../../tools/resources/resolve.mjs';

export { sourcePath };

function resolve(path: fs.PathOrFileDescriptor) {
  return typeof path === 'string' ? sourcePath(path) : path;
}
export const readFileSync: typeof fs.readFileSync = ((path: fs.PathOrFileDescriptor, options?: Parameters<typeof fs.readFileSync>[1]) =>
  fs.readFileSync(resolve(path), options ?? {})) as typeof fs.readFileSync;
export const readFile: typeof fs.promises.readFile = ((path: Parameters<typeof fs.promises.readFile>[0], options?: Parameters<typeof fs.promises.readFile>[1]) =>
  fs.promises.readFile(typeof path === 'string' ? sourcePath(path) : path, options ?? {})) as typeof fs.promises.readFile;
export { writeFileSync, existsSync, createReadStream } from 'node:fs';
export { mkdir, writeFile, stat } from 'node:fs/promises';
