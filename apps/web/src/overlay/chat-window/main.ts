import { createApp } from 'vue'
import { i18n } from '../i18n'
import ChatWindow from './ChatWindow.vue'
import '../chat/emote.css'

createApp(ChatWindow).use(i18n).mount('#app')
