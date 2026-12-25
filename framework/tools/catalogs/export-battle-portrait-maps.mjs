// Compact the independently observed original GDI fixture for runtime use.
// Observation remains in export-original-battle-portraits-gdi.py; this script
// does not approximate nearest colors or depend on product rendering code.
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';

const fixturePath = 'tests/fixtures/original-battle-portraits-gdi.json';
const outputPath = 'framework/data/catalog/native-battle-portraits-gdi.json';
const bytes = readFileSync(fixturePath);
const fixture = JSON.parse(bytes);
assert.equal(fixture.coverage.complete, true, 'Partial observations cannot build the runtime catalog');
assert.equal(fixture.coverage.contexts, 8370);
assert.equal(fixture.coverage.sourcePaletteGroups, 2);
assert.equal(fixture.coverage.uniqueFullImagesChecked, 300);
const resources = Object.fromEntries(Object.entries(fixture.images).map(([name, image]) => [name, image.sourcePalette]));
const used = [0, 1].map(group => [...new Set(Object.values(fixture.images)
  .filter(image => image.sourcePalette === group)
  .flatMap(image => image.sourceIndexCounts.map(([index]) => index)))].sort((a, b) => a - b));
const maps = [], contextMaps = [], contexts = [];
const mapIds = new Map(), contextMapIds = new Map();
function intern(values, ids, value) {
  const key = JSON.stringify(value);
  if (!ids.has(key)) { ids.set(key, values.length); values.push(value); }
  return ids.get(key);
}
for (let background = 0; background < 9; background++) for (let sex = 0; sex < 2; sex++) {
  for (let playerClass = 0; playerClass < 31; playerClass++) for (let enemy = 0; enemy < 15; enemy++) {
    const key = `${background}:${sex}:${playerClass}:${enemy}`;
    const context = fixture.contexts[key];
    assert.ok(context, `Missing original constructor context ${key}`);
    const pair = [0, 1].map(group => {
      const observation = fixture.observations[context.observations[group]];
      assert.equal(observation.sourcePalette, group);
      assert.equal(observation.palette, context.palette);
      const indices = fixture.indexMaps[observation.indexMap];
      assert.equal(indices.length, 256);
      const sparse = used[group].filter(index => index !== indices[index]).map(index => [index, indices[index]]);
      return intern(maps, mapIds, sparse);
    });
    contexts.push(intern(contextMaps, contextMapIds, pair));
  }
}
const catalog = { sourceSha256: fixture.sourceSha256,
  fixtureSha256: createHash('sha256').update(bytes).digest('hex'),
  dimensions: [9, 2, 31, 15], resources, maps, contextMaps, contexts };
const output = JSON.stringify(catalog) + '\n';
if (process.argv.includes('--check')) assert.equal(readFileSync(outputPath, 'utf8'), output);
else writeFileSync(outputPath, output);
console.log(JSON.stringify({ verified: process.argv.includes('--check'), resources: Object.keys(resources).length,
  contexts: contexts.length, contextMaps: contextMaps.length, maps: maps.length, bytes: Buffer.byteLength(output) }));
