import '@openvue/openicons/primeicons.css'
import './style.css'
import OpenVue from 'openvue/config'
import ToastService from 'openvue/toastservice'
import { createApp } from 'vue'
import { ignoreHeldEnter } from '../heldEnter'
import { i18n } from '../i18n'
import { holdComposingEnter } from '../ime'
import App from './App.vue'
import { startLanguage } from './language'
import { numberTypingPt } from './numberTyping'
import { filterNamePt, openVueLocale } from './openVueLocale'
import { router } from './router'
import { startTheme, theme } from './theme'

startTheme()
holdComposingEnter()
ignoreHeldEnter()
void startLanguage().then(() => {
  createApp(App)
    .use(i18n)
    .use(router)
    // OpenVue stays in its dark scheme (admin/index.html carries the class); a light theme turns the surfaces around.
    // `locale` is merged into OpenVue's defaults; only the strings our components show or read aloud are translated.
    .use(OpenVue, {
      theme: { preset: theme, options: { darkModeSelector: '.app-dark' } },
      locale: openVueLocale(),
      pt: { inputnumber: numberTypingPt, ...filterNamePt },
    })
    .use(ToastService)
    .mount('#app')
})
