/// <reference types="vitest/config" />
import { fileURLToPath } from 'node:url'
import { svelte } from '@sveltejs/vite-plugin-svelte'
import { defineConfig } from 'vite'

// The SDK is used from its TypeScript source (the published package carries src/), so the window
// gets its browser-safe modules and none of the Node build.
export default defineConfig({
  plugins: [svelte()],
  clearScreen: false,
  resolve: {
    alias: {
      hermitbox: fileURLToPath(
        new URL('node_modules/hermitbox/src/index.ts', import.meta.url),
      ),
    },
  },
  server: { port: 5173, strictPort: true },
  build: {
    target: 'es2022',
    outDir: 'dist',
    emptyOutDir: true,
    chunkSizeWarningLimit: 2000,
  },
  test: { environment: 'jsdom', include: ['src/**/*.test.ts'] },
})
