import { schemas } from '../../shared/cvpack/schemas.ts'
import { defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
export default defineConfig({
  base: './',
  plugins: [vue(), schemas],
  server: { fs: { allow: [import.meta.dirname] } },
  build: {
    cssCodeSplit: false,
    rolldownOptions: { output: { entryFileNames: 'panel.js', assetFileNames: '[name][extname]' } },
  },
})
