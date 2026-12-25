// Compact independently observed ordinary-battle GDI indices for runtime use.
// This uses observed numeric mappings; it does not approximate palette colors.
import { readFileSync, writeFileSync } from 'node:fs';
import { createHash } from 'node:crypto';
import assert from 'node:assert/strict';

const fixturePath = 'tests/fixtures/original-battle-retained-gdi.json';
const outputPath = 'framework/data/catalog/native-battle-retained-gdi.json';
const bytes = readFileSync(fixturePath);
const fixture = JSON.parse(bytes);
assert.equal(fixture.coverage.complete, true, 'Partial observations cannot build the runtime catalog');
assert.equal(fixture.coverage.contexts, 8370);
assert.equal(fixture.coverage.uniqueFullImagesChecked, Object.keys(fixture.images).length);
const groups = fixture.sourcePalettes.length;
const resources = Object.fromEntries(Object.entries(fixture.images).map(([resource, image]) => [resource, image.sourcePalette]));
const used = Array.from({ length: groups }, (_, group) => [...new Set(Object.values(fixture.images)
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
    const groupMaps = Array.from({ length: groups }, (_, group) => {
      const observationId = context.observations[group];
      // Background source groups only exist in their own original context.
      if (observationId === undefined) return null;
      const observation = fixture.observations[observationId];
      assert.equal(observation.sourcePalette, group);
      assert.equal(observation.palette, context.palette);
      const indices = fixture.indexMaps[observation.indexMap];
      assert.equal(indices.length, 256);
      const sparse = used[group].filter(index => index !== indices[index]).map(index => [index, indices[index]]);
      return intern(maps, mapIds, sparse);
    });
    contexts.push(intern(contextMaps, contextMapIds, groupMaps));
  }
}
const catalog = { sourceSha256: fixture.sourceSha256,
  fixtureSha256: createHash('sha256').update(bytes).digest('hex'),
  dimensions: [9, 2, 31, 15], resources, maps, contextMaps, contexts };
const output = JSON.stringify(catalog) + '\n';
if (process.argv.includes('--check')) assert.equal(readFileSync(outputPath, 'utf8'), output);
else writeFileSync(outputPath, output);
console.log(JSON.stringify({ verified: process.argv.includes('--check'), resources: Object.keys(resources).length,
  contexts: contexts.length, sourcePaletteGroups: groups, contextMaps: contextMaps.length,
  maps: maps.length, bytes: Buffer.byteLength(output) }));
