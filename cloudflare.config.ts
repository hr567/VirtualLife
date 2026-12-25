import { bindings, defineConfig } from 'cf/config';

// No default invocation may claim the production hostname.
export default defineConfig(({mode}) => {
  const production = mode === 'release';
  return {
    worker: {
      name: production ? 'virtual-life' : 'virtual-life-preview',
      compatibilityDate: '2026-12-13',
      entrypoint: './frontend/edge/worker.js',
      env: { ART: bindings.r2({name:production ? 'virtual-life-assets' : 'virtual-life-preview-assets'}) },
      assets: { notFoundHandling:'none' },
      domains: production ? ['virtual-life.app'] : [],
      workersDev: !production,
      previewUrls: !production,
      cache: { enabled:true },
      observability: { enabled:true, traces:{enabled:true,headSamplingRate:0.01} }
    }
  };
});
