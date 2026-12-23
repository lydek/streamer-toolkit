import { createApp } from 'vue'
import { ignoreHeldEnter } from '../heldEnter'
import { holdComposingEnter } from '../ime'
import { t } from './console'
import ConsoleApp from './ConsoleApp.vue'
import './console.css'

holdComposingEnter()
ignoreHeldEnter()
document.title = t('pageTitle')
createApp(ConsoleApp).mount('#app')
