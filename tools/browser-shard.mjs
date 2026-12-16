import { readFile, writeFile } from 'node:fs/promises';
import { browserShard } from './verify-browser-coverage.mjs';

const [current, total] = process.argv.slice(2).map(Number);
const list = JSON.parse(await readFile('.cache/ci/browser-tests.json', 'utf8'));
const cases = browserShard(list, current, total);
await writeFile('.cache/ci/browser-shard.txt', cases.join('\n') + '\n');
console.log(`Selected ${cases.length} browser tests for shard ${current}/${total}`);
