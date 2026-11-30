import { createApp } from 'vue'
import { i18n } from '../i18n'
import CreditsOverlay from './CreditsOverlay.vue'

createApp(CreditsOverlay).use(i18n).mount('#app')
