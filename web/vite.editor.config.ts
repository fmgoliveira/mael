import { defineConfig } from 'vite';

/**
 * The standalone editor bundle of the Android composer (`npm run build:editor`). It is written into
 * the app's assets with fixed file names, so a rebuild only changes what really changed.
 */
// Run from web/ (the npm script does): `root` is relative to it, `outDir` to `root`.
const root = 'src/editor-app';
const out = '../../../android/app/src/main/assets/editor';

export default defineConfig({
  root,
  base: './',
  publicDir: false,
  build: {
    outDir: out,
    emptyOutDir: true,
    target: 'es2022',
    sourcemap: false,
    assetsInlineLimit: 0,
    modulePreload: false,
    rollupOptions: {
      output: {
        entryFileNames: 'editor.js',
        chunkFileNames: '[name].js',
        assetFileNames: '[name][extname]',
      },
    },
  },
});
