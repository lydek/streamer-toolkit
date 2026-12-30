// Finds the page folders and wires them into the app's router and strings; nothing in the app is changed.
import type { RouteComponent } from 'vue-router'
import { router } from '../src/admin/router'
import { i18n } from '../src/i18n'
import type { Messages } from '../src/overlay/i18n'
import { type PageMeta, addPages, overlayMessages } from './pages'

const metas = import.meta.glob<PageMeta>('./pages/*/page.json', { eager: true, import: 'default' })
const components = import.meta.glob<RouteComponent>('./pages/*/Page.vue')
const strings = import.meta.glob<Messages>('./pages/*/zh-TW.json', { eager: true, import: 'default' })

// The app's own pages and strings stay as they are in that mode (vite.config.ts).
if (!__APP_PAGES__) {
  i18n.global.setLocaleMessage(
    'zh-TW',
    Object.values(strings).reduce(overlayMessages, i18n.global.getLocaleMessage('zh-TW')) as Messages,
  )
  addPages(
    router,
    // A folder without a route only replaces app files (vite.config.ts).
    Object.entries(metas).filter(([, meta]) => meta.route !== undefined).map(([file, meta]) => {
      const dir = file.slice(0, file.lastIndexOf('/'))
      return { dir, meta, component: components[`${dir}/Page.vue`] }
    }),
  )
  // The template editor counts as the page its template is picked on. Loaded late: the store reads its strings at once.
  router.beforeEach(async (to) => {
    if (to.path === '/template-editor') to.meta.navPath = (await import('./pages/template-editor/store')).navPath(to)
  })
}
