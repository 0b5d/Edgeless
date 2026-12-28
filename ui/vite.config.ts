import { defineConfig } from 'vite';
import preact from '@preact/preset-vite';
import { fileURLToPath } from 'node:url';
// MOCK=1 builds the stand-in with made-up data, for trying the interface in a browser.
const mock = process.env.MOCK === '1';
export default defineConfig(({ command }) => ({
  plugins: [preact()],
  resolve: { alias: command === 'build' && !mock ? [{ find: /^\.\/mock$/, replacement: fileURLToPath(new URL('./src/mock-none.ts', import.meta.url)) }] : [] },
  build: { target: 'chrome110', modulePreload: false, assetsInlineLimit: 0, outDir: mock ? 'dist-mock' : 'dist' },
}));
