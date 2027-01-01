import { createApp } from 'vue'
import { createI18n } from 'vue-i18n'
import App from './App.vue'
import zh from '../localization/zh-CN.json'
import en from '../localization/en-US.json'
import './styles.css'

const messages = { 'zh-CN': zh, 'en-US': en }
function preferred() {
  const locales = Object.keys(messages)
  try {
    const saved = localStorage.getItem('craftverse.panel.locale')
    if (saved && locales.includes(saved)) return saved
  } catch {
    // Storage can be disabled, especially for an embedded network client.
  }
  for (const lang of navigator.languages?.length ? navigator.languages : [navigator.language]) {
    const code = locales.find((name) => lang.toLowerCase().split(/[-_]/)[0] === name.slice(0, 2))
    if (code) return code
  }
  return 'zh-CN'
}
const i18n = createI18n({ legacy: false, messages, locale: preferred(), fallbackLocale: 'zh-CN' })
window.addEventListener('languagechange', () => {
  i18n.global.locale.value = preferred() as keyof typeof messages
})
createApp(App).use(i18n).mount('#app')
