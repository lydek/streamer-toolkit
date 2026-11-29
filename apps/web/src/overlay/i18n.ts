import { createI18n, type LocaleMessageValue, type VueMessageType } from 'vue-i18n'
import overlay from '../locales/zh-TW/overlay.json'

export type Messages = Record<string, LocaleMessageValue<VueMessageType>>

// Overlays load only overlay.json (overlay/i18n.test.ts checks every key they use is in it); the admin window gives
// this same instance every file (src/i18n.ts), so code shared with overlays (alertTitle) sees one i18n.
// Messages are precompiled by @intlify/unplugin-vue-i18n, so the strict CSP needs no 'unsafe-eval'.
export const i18n = createI18n({
  legacy: false,
  locale: 'zh-TW',
  fallbackLocale: 'zh-TW',
  messages: { 'zh-TW': overlay as Messages },
})
