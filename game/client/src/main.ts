import { createApp } from 'vue'
import App from './App.vue'
import { i18n, syncLocale } from './i18n'

syncLocale()
window.addEventListener('languagechange', syncLocale)
createApp(App).use(i18n).mount('#app')
