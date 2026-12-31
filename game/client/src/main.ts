import { createApp } from 'vue'
import App from './App.vue'
import { i18n, syncLocale } from './i18n'

syncLocale()
window.addEventListener('languagechange', syncLocale)
createApp(App).use(i18n).mount('#app')

if (import.meta.env.PROD && navigator.serviceWorker) {
  const scope = import.meta.env.BASE_URL
  void navigator.serviceWorker
    .register(scope + 'sw.js', { scope, updateViaCache: 'none' })
    .catch(() => {})
}
