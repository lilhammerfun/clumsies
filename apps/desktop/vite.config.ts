import { defineConfig } from 'vitest/config'
import react from '@vitejs/plugin-react'
import { fileURLToPath, URL } from 'node:url'

export default defineConfig({
  plugins: [react()],
  resolve: { alias: { '@': fileURLToPath(new URL('./src', import.meta.url)) } },
  clearScreen: false,
  server: {
    host: '127.0.0.1',
    port: 1420,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**'] },
  },
  build: {
    target: ['safari15', 'chrome110', 'es2021'],
    rollupOptions: {
      // G6's barrel also re-exports optional plugins (legend, timebar,
      // bubble sets). Only the extensions in space/engine.ts are registered.
      treeshake: { moduleSideEffects: (id) => !id.includes('/@antv/g6/esm/plugins/') },
      output: {
        manualChunks(id) {
          // Keep React's shared CommonJS helper independent of the renderer.
          // Signing in and opening an empty library need neither graph chunk.
          if (id.includes('commonjsHelpers')) return 'runtime'
          if (
            id.includes('/node_modules/@antv/g-lite/') ||
            id.includes('/node_modules/html2canvas/')
          )
            return 'canvas'
        },
      },
    },
  },
  test: { environment: 'jsdom', include: ['src/**/*.test.{ts,tsx}'] },
})
