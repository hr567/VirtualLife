// No LFS files, generated fixtures or web client are present in this workspace.
import { execFileSync } from 'node:child_process';
import { cp, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join, relative, resolve } from 'node:path';
import assert from 'node:assert/strict';

const root = resolve(import.meta.dirname, '../../..');
const metadata = JSON.parse(execFileSync('cargo', ['metadata', '--locked', '--no-deps', '--format-version', '1'],
  { cwd: root, encoding: 'utf8' }));
const components = ['framework/core', 'framework/protocol', 'framework/runtime'];
const owner = file => relative(root, file).replaceAll('\\', '/');
const packages = metadata.packages.filter(pkg => owner(pkg.manifest_path).startsWith('framework/'));
assert.deepEqual(packages.map(pkg => owner(pkg.manifest_path).slice(0,-11)).sort(), components);
for (const pkg of packages) {
  for (const dep of pkg.dependencies) {
    if (dep.path) assert.ok(components.includes(owner(dep.path)), pkg.name + ' depends on ' + dep.path);
  }
  for (const target of pkg.targets) {
    assert.ok(owner(target.src_path).startsWith('framework/'), 'External target ' + target.src_path);
  }
}

const cwd = await mkdtemp(join(tmpdir(), 'virtual-life-framework-'));
try {
  const workspace = await readFile(join(root, 'Cargo.toml'), 'utf8');
  await writeFile(join(cwd, 'Cargo.toml'), workspace.replace(/members\s*=\s*\[[^\]]*\]/,
    'members = ' + JSON.stringify(components)));
  for (const item of ['rust-toolchain.toml','Cargo.lock', ...components, 'framework/data/catalog', 'framework/data/manifest.json']) {
    await cp(join(root,item), join(cwd,item), {recursive:true});
  }
  // Cargo prunes the other workspace packages from the temporary lockfile.
  const options = { cwd, stdio: 'inherit', env: {...process.env, CARGO_TARGET_DIR:metadata.target_directory} };
  execFileSync('cargo', ['test','--workspace','--all-targets'], options);
  execFileSync('cargo', ['check','--locked','--workspace','--all-features'], options);
} finally {
  await rm(cwd,{recursive:true,force:true});
}
