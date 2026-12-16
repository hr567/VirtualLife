import assert from 'node:assert/strict';
import { test } from 'node:test';
import { browserShard, verifyBrowserCoverage } from './verify-browser-coverage.mjs';

function report(ids, shard = null, executed = true) {
  return {
    config: { shard }, errors: [],
    suites: [{ suites: [{ specs: ids.map(id => ({
      id, title: `test ${id}`, ok: true,
      tests: [{ projectId: '', projectName: '', expectedStatus: 'passed', status: executed ? 'expected' : 'skipped', results: executed ? [{ status: 'passed' }] : [] }],
    })) }] }],
  };
}

function fixture() {
  const list = report(['a', 'b', 'c', 'd'], null, false);
  const shards = ['a', 'b', 'c', 'd'].map(id => report([id]));
  return { list, shards, merged: report(['a', 'b', 'c', 'd']) };
}

test('all expected tests must pass in both the individual shards and merged blobs', () => {
  const { list, shards, merged } = fixture();
  for (const spec of merged.suites[0].suites[0].specs) delete spec.tests[0].projectId;
  assert.deepEqual(verifyBrowserCoverage(list, shards, { merged }), { tests: 4, shards: 4 });
});

test('a missing test, duplicate test or unexpected test blocks deployment', () => {
  const { list, shards } = fixture();
  shards[0].suites = [];
  assert.throws(() => verifyBrowserCoverage(list, shards), /missing 1 test/);
  shards[0] = report(['b'], { current: 1, total: 4 });
  assert.throws(() => verifyBrowserCoverage(list, shards), /duplicate test/);
  shards[0] = report(['unknown'], { current: 1, total: 4 });
  assert.throws(() => verifyBrowserCoverage(list, shards), /unexpected test/);
});

test('round-robin selection spreads adjacent cases and preserves the full test name', () => {
  const list = report(['a','b','c','d','e'], null, false);
  const suite = list.suites[0].suites[0];
  suite.title = 'original';
  for (const spec of suite.specs) spec.file = 'game.spec.ts';
  assert.deepEqual(browserShard(list, 1, 2), ['a','c','e'].map(id => 'game.spec.ts › original › test ' + id));
  assert.deepEqual(browserShard(list, 2, 2), ['b','d'].map(id => 'game.spec.ts › original › test ' + id));
  assert.throws(() => browserShard(list, 3, 2), /Invalid shard/);
  assert.throws(() => browserShard(list, 1, 0), /Invalid shard/);
  assert.throws(() => browserShard(list, 6, 6), /Empty browser/);
});

test('missing, swapped or twice-sharded reports block deployment', () => {
  const { list, shards } = fixture();
  assert.throws(() => verifyBrowserCoverage(list, shards.slice(0, 3)), /Missing shard/);
  assert.throws(() => verifyBrowserCoverage(list, shards.toReversed()), /Wrong shard/);
  shards[3].config.shard = { current: 4, total: 5 };
  assert.throws(() => verifyBrowserCoverage(list, shards), /second sharding pass/);
});

test('listing a test without executing it does not satisfy coverage', () => {
  const { list, shards } = fixture();
  const execution = shards[0].suites[0].suites[0].specs[0].tests[0];
  execution.results = [];
  assert.throws(() => verifyBrowserCoverage(list, shards), /not executed/);
  for (const status of ['failed', 'timedOut', 'skipped', 'interrupted']) {
    execution.results = [{ status }];
    assert.throws(() => verifyBrowserCoverage(list, shards), /failed, skipped or interrupted/);
  }
  execution.expectedStatus = 'skipped';
  assert.throws(() => verifyBrowserCoverage(list, shards), /test must run/);
});

test('global Playwright errors and incomplete blob merges block deployment', () => {
  const { list, shards, merged } = fixture();
  shards[0].errors.push({ message: 'worker crashed' });
  assert.throws(() => verifyBrowserCoverage(list, shards, { merged }), /outside individual tests/);
  shards[0].errors = [];
  const results = merged.suites[0].suites[0].specs[0].tests[0].results;
  results.push({ status: 'passed' });
  assert.throws(() => verifyBrowserCoverage(list, shards, { merged }), /duplicate executions/);
  results.pop();
  merged.suites[0].suites[0].specs.pop();
  assert.throws(() => verifyBrowserCoverage(list, shards, { merged }), /Merged blob report: missing/);
});
