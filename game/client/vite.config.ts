import vue from '@vitejs/plugin-vue'
import {defineConfig} from 'vite'

export default defineConfig({
  plugins: [vue()],
  define: { __BUILD__: JSON.stringify(process.env.CV_VERSION ?? 'local-dev') },
})
