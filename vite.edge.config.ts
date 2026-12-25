import { defineConfig } from 'vite';
import { cloudflare } from '@cloudflare/vite-plugin';
import { readFileSync } from 'node:fs';

// The client was built separately with the test API disabled. Keep all file
// names intact, including the hashes that the existing service worker verifies.
export default defineConfig({
  publicDir: JSON.parse(readFileSync('.cache/edge/build.json','utf8')).staticRoot,
  plugins: [cloudflare({types:{generate:false}})],
  environments: {client:{build:{rolldownOptions:{input:'frontend/edge/client.js'}}}},
  build: { outDir:'.cache/edge/dist', target:'es2022' }
});
