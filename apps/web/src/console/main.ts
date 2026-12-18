import { createApp } from 'vue'
import { holdComposingEnter } from '../ime'
import ConsoleApp from './ConsoleApp.vue'
import './console.css'

holdComposingEnter()
createApp(ConsoleApp).mount('#app')
