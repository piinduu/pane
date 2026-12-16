import { fileURLToPath, URL } from 'node:url'
import vue from '@vitejs/plugin-vue'
import { defineConfig } from 'vitest/config'

const tauriDebug = !!process.env.TAURI_ENV_DEBUG

export default defineConfig({
  plugins: [vue()],
  resolve: {
    alias: {
      '@': fileURLToPath(new URL('./src', import.meta.url)),
    },
  },
  // Tauri expects a fixed port and its own CLI output in the terminal.
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: {
      ignored: ['**/src-tauri/**'],
    },
  },
  envPrefix: ['VITE_', 'TAURI_ENV_'],
  build: {
    // WebView2 is evergreen Chromium, so there is no need to transpile for older engines.
    target: 'chrome120',
    minify: tauriDebug ? false : 'oxc',
    sourcemap: tauriDebug,
    rolldownOptions: {
      input: {
        menubar: fileURLToPath(new URL('./menubar.html', import.meta.url)),
        dock: fileURLToPath(new URL('./dock.html', import.meta.url)),
        flyout: fileURLToPath(new URL('./flyout.html', import.meta.url)),
      },
    },
  },
  test: {
    environment: 'happy-dom',
    include: ['src/**/*.spec.ts'],
  },
})
