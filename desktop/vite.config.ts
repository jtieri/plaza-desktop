import { readFileSync } from 'node:fs';
import { fileURLToPath, URL } from 'node:url';
import { defineConfig } from 'vite';
import vue from '@vitejs/plugin-vue';

const here = (path: string): string => fileURLToPath(new URL(path, import.meta.url));

// Shown in the About and loading windows next to the app's own version
const upstreamVersion: string = JSON.parse(
  readFileSync(here('./upstream/package.json'), 'utf8'),
).version;

// The desktop target is a third sibling of upstream's `web` and `mobile` targets: our
// entry point and platform live in ./src, everything else is compiled straight out of
// the submodule through the same aliases upstream uses.
export default defineConfig({
  root: here('./src'),
  // Relative asset URLs, so the bundle loads from Tauri's custom protocol
  base: '',
  envDir: here('.'),
  publicDir: false,
  clearScreen: false,

  plugins: [
    vue({
      template: {
        compilerOptions: {
          isCustomElement: tag => tag.startsWith('altcha-'),
        },
      },
    }),
  ],

  resolve: {
    alias: {
      '@desktop': here('./src'),
      '@app': here('./upstream/src/app'),
      '@ui': here('./upstream/src/ui'),
      '@web': here('./upstream/src/web'),
      '@locales': here('./upstream/src/locales'),
      'hls.js': 'hls.js/dist/hls.light.mjs',
    },
  },

  define: {
    __APP_VERSION__: JSON.stringify(`ui ${upstreamVersion}`),
    __VUE_I18N_LEGACY_API__: false,
    __INTLIFY_PROD_DEVTOOLS__: false,
  },

  css: {
    preprocessorOptions: {
      scss: {
        silenceDeprecations: ['import'],
      },
    },
  },

  // Tauri expects a fixed port and fails rather than silently picking another
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },

  build: {
    outDir: here('./dist'),
    emptyOutDir: true,
    // WebKitGTK 2.40+, WebView2, and WKWebView on macOS 13+ all handle this
    target: 'es2022',
    rollupOptions: {
      output: {
        manualChunks: id => (id.includes('/node_modules/') ? 'vendor' : undefined),
      },
    },
  },
});
