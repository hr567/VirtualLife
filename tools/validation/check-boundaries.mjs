// Check every local edge, including optional and target-specific dependencies.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { globSync, readFileSync } from 'node:fs';
import { dirname, relative, resolve, sep } from 'node:path';

const root = resolve(import.meta.dirname, '../..');
const location = file => relative(root, file).split(sep).join('/');
const { packages } = JSON.parse(execFileSync('cargo',
  ['metadata', '--locked', '--no-deps', '--format-version', '1'], { cwd: root, encoding: 'utf8' }));
const core = 'framework/core', protocol = 'framework/protocol', runtime = 'framework/runtime';
const common = 'frontend/client/render-common', render = 'frontend/client/render';
const allowed = new Map([
  [core, []], [protocol, []], [runtime, [core, protocol]],
  [common, [protocol]],
  ['graphics-2d', [protocol, common]], ['graphics-2dhd', [common]], ['graphics-3d', [common]],
  [render, [common, 'graphics-2dhd', 'graphics-3d', protocol]],
  ['frontend/client/web', [runtime, protocol, render, 'graphics-2d']],
  ['frontend/client/artwork', ['graphics-2d']],
  ['tests/integration', [core, runtime, protocol, 'graphics-2d', render]],
]);

for (const pkg of packages) {
  const owner = location(dirname(pkg.manifest_path));
  assert.ok(allowed.has(owner), 'Classify new workspace member ' + owner);
  for (const dep of pkg.dependencies) {
    if (dep.path) {
      const target = location(dep.path);
      assert.ok(allowed.get(owner).includes(target), owner + ' depends on ' + target);
    }
    if (owner === core || owner === protocol) {
      assert.ok(!/^bevy(?:_|$)/.test(dep.name), owner + ' imports ECS dependency ' + dep.name);
    }
    if (owner.startsWith('framework/')) {
      assert.ok(!['web-sys', 'js-sys', 'wasm-bindgen', 'wgpu', 'winit'].includes(dep.name),
        owner + ' directly imports a platform library ' + dep.name);
    }
  }
  for (const target of pkg.targets) {
    const src = location(target.src_path);
    const scenario = owner === 'tests/integration' && target.kind.includes('example') && src.startsWith('tests/scenarios/');
    assert.ok(scenario || src.startsWith(owner + '/'), 'External target ' + src);
  }
}
for (const file of globSync('frontend/client/*/src/**/*.rs', { cwd: root })) {
  const source = readFileSync(resolve(root, file), 'utf8');
  assert.doesNotMatch(source, /^\s*(?!\/\/).*?\bGameHost\b/m, file + ' accesses game state directly');
}
assert.equal(packages.length, allowed.size, 'Missing workspace members');
console.log('Checked dependencies of ' + packages.length + ' workspace members');
