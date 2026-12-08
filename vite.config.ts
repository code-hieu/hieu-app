import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  root: 'frontend',
  plugins: [svelte()],
  server: {
    host: '127.0.0.1',
    port: 1420,
    strictPort: true,
  },
});
