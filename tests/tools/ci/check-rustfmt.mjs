// Rustfmt does not follow modules registered through include!.
import { execFileSync } from 'node:child_process';
import { globSync } from 'node:fs';

const files = [
  'tests/support/reference_sprite.rs',
  ...globSync('tests/regression/**/*.rs').sort(),
];
execFileSync('rustfmt', ['--edition', '2024', '--config', 'skip_children=true', '--check', ...files],
  { stdio: 'inherit' });
