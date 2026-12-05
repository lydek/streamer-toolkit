import { createApp } from 'vue'
import { i18n } from '../i18n'
import SongsOverlay from './SongsOverlay.vue'

createApp(SongsOverlay).use(i18n).mount('#app')
