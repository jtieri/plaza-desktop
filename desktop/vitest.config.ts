import { mergeConfig } from 'vite';
import { defineConfig } from 'vitest/config';
import viteConfig from './vite.config.ts';

export default mergeConfig(
  viteConfig,
  defineConfig({
    test: {
      // `invoke` reaches for window.__TAURI_INTERNALS__, which the mocks install
      environment: 'happy-dom',
      include: ['**/*.test.ts'],
    },
  }),
);
