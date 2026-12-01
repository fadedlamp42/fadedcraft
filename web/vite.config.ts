import tailwindcss from '@tailwindcss/vite'
import react from '@vitejs/plugin-react'
import { defineConfig } from 'vite'

// in development the rust server runs on :8425; vite proxies the api to it
export default defineConfig({
  plugins: [react(), tailwindcss()],
  server: {
    port: 5180,
    proxy: { '/api': { target: 'http://127.0.0.1:8425', changeOrigin: true } },
  },
})
