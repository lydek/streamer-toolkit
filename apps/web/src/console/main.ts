import { createApp } from 'vue'
import { holdComposingEnter } from '../ime'
import { t } from './console'
import ConsoleApp from './ConsoleApp.vue'
import './console.css'

holdComposingEnter()
document.title = t('pageTitle')
createApp(ConsoleApp).mount('#app')
