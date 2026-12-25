import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';

const read = file => readFile(file, 'utf8');
const snapshot = JSON.parse(await read('docs/development/dependencies-snapshot.json'));
const manifest = JSON.parse(await read('package.json'));
const frozen = new Map(snapshot.results.map(result => [`${result.ecosystem}:${result.name}`, result]));
// pnpm lockfile v9 has two YAML documents, one for pnpm itself. Match the
// package header and its own resolution together, never peer snapshot keys.
const integrities = new Map();
const lockfile = await read('pnpm-lock.yaml');
for (const [, key, hash] of lockfile.matchAll(/^  '?([^'\s]+)'?:\r?\n    resolution: \{integrity: ([^,}]+)[,}]/gm)) {
  assert.ok(!integrities.has(key), 'Duplicate resolution for ' + key);
  integrities.set(key, hash);
}
const npm = { ...manifest.dependencies, ...manifest.devDependencies, pnpm: manifest.packageManager.slice('pnpm@'.length) };
assert.equal(manifest.packageManager, 'pnpm@' + npm.pnpm);
for (const [name, version] of Object.entries(npm)) {
  const record = frozen.get('npm:' + name);
  assert.equal(version, record?.version, name + ' differs from the dependency snapshot');
  assert.ok(record.checkedAt || (record.lockVerifiedOn && record.addedInCommit), 'Missing provenance for ' + name);
  assert.ok(record.integrity, 'Missing integrity for ' + name);
  assert.equal(integrities.get(name + '@' + version), record.integrity, name + ' lockfile integrity differs from the snapshot');
}
const lock = await read('Cargo.lock');
const packages = lock.split('[[package]]').map(block => ({
  name: block.match(/^name = "([^"]+)"/m)?.[1],
  version: block.match(/^version = "([^"]+)"/m)?.[1],
  checksum: block.match(/^checksum = "([^"]+)"/m)?.[1],
}));
const direct = new Set();
const members = (await read('Cargo.toml')).match(/members\s*=\s*\[([^\]]+)\]/)[1];
const manifests = Array.from(members.matchAll(/"([^"]+)"/g), match => match[1] + '/Cargo.toml');
for (const file of ['Cargo.toml', ...manifests]) {
  let dependencySection = false;
  for (const line of (await read(file)).split(/\r?\n/)) {
    const section = line.match(/^\[(.+)\]$/);
    if (section) { dependencySection = /(?:^|\.)dependencies$/.test(section[1]); continue; }
    if (!dependencySection || /\bpath\s*=/.test(line)) continue;
    const declaration = line.match(/^([\w-]+)\s*=\s*(.+)$/);
    if (!declaration) continue;
    const [, name, value] = declaration, record = frozen.get(`cargo:${name}`);
    assert.ok(record, `${file}: ${name} is absent from the stable-release snapshot`);
    if (!/workspace\s*=\s*true/.test(value)) {
      assert.ok(value.includes(`"=${record.version}"`), `${file}: ${name} must pin exactly ${record.version}`);
    }
    const installed = packages.find(item => item.name === name && item.version === record.version);
    assert.equal(installed?.checksum, record.checksum, `${name} Cargo checksum differs from the official registry`);
    direct.add(name);
  }
}
console.log(`Verified ${direct.size} Rust dependencies, ${Object.keys(manifest.devDependencies).length} npm dependencies and pnpm against the baseline and its recorded supplements.`);
