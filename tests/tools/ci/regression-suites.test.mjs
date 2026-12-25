import assert from 'node:assert/strict';
import { globSync, readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { test } from 'node:test';

const root = resolve(import.meta.dirname, '../../..');
const sources = pattern => globSync(pattern, { cwd: root }).map(name => resolve(root, name));
const read = file => readFileSync(file, 'utf8');

test('every regression module is registered exactly once in a public or private suite', () => {
  const registrations = new Set();
  function visit(file) {
    assert.ok(!registrations.has(file), 'Duplicate regression module ' + file);
    registrations.add(file);
    // Rust resolves explicit paths against the source file containing the declaration.
    for (const [, child] of read(file).matchAll(/#\[path\s*=\s*"([^"]+)"\]/g)) {
      visit(resolve(dirname(file), child));
    }
    if (file.endsWith('mod.rs')) {
      for (const [, child] of read(file).matchAll(/^\s*(?:pub\(crate\) )?mod (\w+);/gm)) {
        visit(resolve(dirname(file), child + '.rs'));
      }
    }
  }
  for (const file of sources('tests/integration/tests/public_*.rs')) {
    visit(file);
    registrations.delete(file);
  }
  for (const component of ['core', 'runtime']) {
    for (const file of sources('framework/' + component + '/src/**/*.rs')) {
      for (const [, suite] of read(file).matchAll(/crate::regression!\("([^"]+)"\);/g)) {
        visit(resolve(root, 'tests/regression', component, suite, 'mod.rs'));
      }
    }
  }
  assert.deepEqual([...registrations].sort(), sources('tests/regression/**/*.rs').sort());
});
