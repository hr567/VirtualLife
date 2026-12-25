// The deployment gate compares actual executions with the unsharded test list.
import assert from 'node:assert/strict';
import { readFile, readdir } from 'node:fs/promises';
import path from 'node:path';
import { pathToFileURL } from 'node:url';

function testsIn(report) {
  assert.deepEqual(report.errors, [], 'Playwright reported errors outside individual tests');
  const tests = [];
  function visit(suite, titles = []) {
    for (const spec of suite.specs ?? []) {
      assert.equal(typeof spec.id, 'string', 'Missing Playwright test ID');
      for (const test of spec.tests) {
        // Blob merges omit projectId; projectName is present in both formats.
        tests.push({ key: JSON.stringify([spec.id, test.projectName ?? '']), spec, test, titles });
      }
    }
    for (const child of suite.suites ?? []) visit(child, [...titles, child.title]);
  }
  for (const suite of report.suites) visit(suite);
  return tests;
}

// Playwright's contiguous shards concentrate the slow WebGPU scenes in a
// single job. Deal the unsharded inventory round-robin, including nested tests.
export function browserShard(list, current, total) {
  assert.equal(list.config.shard, null, 'The expected test list must be unsharded');
  assert.ok(Number.isInteger(total) && total > 0, 'Invalid shard total');
  assert.ok(Number.isInteger(current) && current >= 1 && current <= total, 'Invalid shard index');
  const assigned = testsIn(list).filter((_, i) => i % total === current - 1);
  assert.ok(assigned.length, 'Empty browser shard');
  return assigned.map(({ spec, test, titles }) => {
    const project = test.projectName ? ['[' + test.projectName + ']'] : [];
    const parts = [...project, spec.file, ...titles, spec.title];
    assert.ok(parts.every(part => part && !/[\r\n›]/.test(part)), 'Invalid Playwright test-list title');
    return parts.join(' › ');
  });
}

function verifyExecutions(expected, reports, label) {
  const seen = new Set();
  for (const report of reports) {
    for (const { key, spec, test } of testsIn(report)) {
      assert.ok(expected.has(key), `${label}: unexpected test ${spec.title} (${key})`);
      assert.ok(!seen.has(key), `${label}: duplicate test ${spec.title} (${key})`);
      seen.add(key);
      assert.equal(test.expectedStatus, 'passed', `${label}: test must run: ${spec.title}`);
      assert.equal(test.status, 'expected', `${label}: test did not pass: ${spec.title}`);
      assert.ok(spec.ok, `${label}: failing test: ${spec.title}`);
      assert.ok(test.results.length > 0, `${label}: test was not executed: ${spec.title}`);
      assert.equal(test.results.length, 1, `${label}: duplicate executions: ${spec.title}`);
      for (const result of test.results) {
        assert.equal(result.status, 'passed', `${label}: failed, skipped or interrupted execution: ${spec.title}`);
      }
    }
  }
  const missing = [...expected.keys()].filter(key => !seen.has(key));
  assert.equal(missing.length, 0, `${label}: missing ${missing.length} test(s): ${missing.map(key => expected.get(key)).join(', ')}`);
  return seen.size;
}

export function verifyBrowserCoverage(list, reports, { shardCount = 4, merged } = {}) {
  assert.equal(list.config.shard, null, 'The expected test list must be unsharded');
  const expected = new Map();
  for (const { key, spec } of testsIn(list)) {
    assert.ok(!expected.has(key), `Duplicate expected test ID: ${key}`);
    expected.set(key, spec.title);
  }
  assert.ok(expected.size > 0, 'The expected test list is empty');
  assert.equal(reports.length, shardCount, `Missing shard report: require ${shardCount}`);
  const count = verifyExecutions(expected, reports, 'Shard reports');
  const assignment = new Map([...expected.keys()].map((key, index) => [key, index % shardCount]));
  for (const [index, report] of reports.entries()) {
    // --test-list selects the cases. Applying --shard as well would split them twice.
    assert.equal(report.config.shard, null, 'Unexpected second sharding pass');
    for (const { key, spec } of testsIn(report)) {
      assert.equal(assignment.get(key), index, 'Wrong shard for ' + spec.title);
    }
  }
  if (merged) verifyExecutions(expected, [merged], 'Merged blob report');
  return { tests: count, shards: reports.length };
}

if (process.argv[1] && import.meta.url === pathToFileURL(path.resolve(process.argv[1])).href) {
  try {
    const [listPath, reportsPath, shardCount = '4'] = process.argv.slice(2);
    assert.ok(listPath && reportsPath, 'Usage: verify-browser-coverage.mjs <test-list.json> <reports-directory> [shard-count]');
    const json = async file => JSON.parse(await readFile(file, 'utf8'));
    const names = (await readdir(reportsPath)).filter(name => /^shard-\d+\.json$/.test(name))
      .sort((a,b) => a.localeCompare(b, 'en', { numeric:true }));
    assert.deepEqual(names, Array.from({length:Number(shardCount)}, (_, i) => 'shard-' + (i+1) + '.json'),
      'Missing or incorrectly numbered shard report');
    const result = verifyBrowserCoverage(await json(listPath), await Promise.all(names.map(name => json(path.join(reportsPath, name)))), {
      shardCount: Number(shardCount), merged: await json(path.join(reportsPath, 'merged.json')),
    });
    console.log(`Verified all ${result.tests} browser tests passed exactly once across ${result.shards} shards and the merged blob report.`);
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
