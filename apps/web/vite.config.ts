/// <reference types="vitest/config" />
import { resolve } from 'node:path'
import { type Plugin, defineConfig } from 'vite'
import vue from '@vitejs/plugin-vue'
import VueI18nPlugin from '@intlify/unplugin-vue-i18n/vite'
import { devDataDeny, devDataDir, devServer, hostProxy } from './dev-server.ts'

// Whatever the spelling of the import (a glob, a computed path), nothing under prototype/ goes into the app.
// Compared lower-case: Windows paths are, whatever case an import spells them in.
const PROTOTYPE = `${resolve(import.meta.dirname, 'prototype').replaceAll('\\', '/').toLowerCase()}/`
const inPrototype = (file: string) => file.replaceAll('\\', '/').toLowerCase().startsWith(PROTOTYPE)
const refusal = (file: string) => `the app must not import the prototype: ${file}`
let asset: string | undefined
// The two checks on what reached a bundle. A worker is bundled in a pass of its own that runs only `worker.plugins`,
// so these also go there (noPrototypeInWorkers).
const bundled: Pick<Plugin, 'moduleParsed' | 'generateBundle'> = {
  moduleParsed({ id }) {
    if (inPrototype(id)) this.error(refusal(id))
  },
  // Vite does not ask about `.html` or `?no-inline` assets; those are always written out, with their source recorded.
  generateBundle(_options, bundle) {
    for (const out of Object.values(bundle)) {
      const from = out.type === 'asset' ? out.originalFileNames.map((name) => resolve(import.meta.dirname, name)) : []
      for (const file of from) if (inPrototype(file)) this.error(refusal(file))
    }
  },
}
const noPrototypeInWorkers: Plugin = { name: 'no-prototype-worker', apply: 'build', ...bundled }
const noPrototype: Plugin = {
  ...bundled,
  name: 'no-prototype',
  apply: 'build',
  // A file taken as an asset (`new URL(…, import.meta.url)`, CSS `url()`) is no module, but each is asked here whether
  // to inline it. shortcut: a reference ending in `?inline` (CSS `url()`, HTML) is inlined without asking, so it passes unseen; only lint and review catch it. Only noted: Vite turns an error thrown here into a warning. Returning nothing keeps Vite's own rule.
  config: () => ({
    build: {
      assetsInlineLimit: (file: string) => {
        if (inPrototype(file)) asset = file
        return undefined
      },
    },
    // A CSS `@import` is inlined before Rollup sees a module. Each rule keeps the file it came from, so every sheet that
    // reached the bundle is checked here, however the import is spelled. Sass and Less are not installed.
    // An inline `postcss` object makes Vite skip any postcss.config.*: the app has none; add its plugins here if it gets one.
    css: {
      postcss: {
        plugins: [
          {
            postcssPlugin: 'no-prototype',
            Once(root: { walk: (visit: (node: { source?: { input: { file?: string } } }) => void) => void }) {
              root.walk((node) => {
                const file = node.source?.input.file
                if (file && inPrototype(file)) throw new Error(refusal(file))
              })
            },
          },
          woff2Icons,
        ],
      },
    },
  }),
  buildStart() {
    asset = undefined
  },
  buildEnd() {
    if (asset) this.error(refusal(asset))
  },
}

type Decl = { prop: string; value: string; remove(): void }
type FontFace = { walkDecls(visit: (decl: Decl) => void): void }
/** The icon font as woff2 only: every engine the toolkit runs in reads it (WebView2, OBS's Chromium, current browsers),
 * and the package's EOT, WOFF, TTF and SVG copies only added about 800 KB to the build. */
export const woff2Icons = {
  postcssPlugin: 'woff2-icons',
  Once(root: { source?: { input: { file?: string } }; walkAtRules(name: string, visit: (rule: FontFace) => void): void }) {
    let found = false
    root.walkAtRules('font-face', (rule) => {
      const decls: Decl[] = []
      rule.walkDecls((decl) => decls.push(decl))
      if (!decls.some((d) => d.prop === 'font-family' && /^['"]?openicons['"]?$/.test(d.value))) return
      found = true
      const sources = decls.filter((d) => d.prop === 'src')
      const woff2 = sources.at(-1)?.value.match(/url\([^)]*\.woff2[^)]*\)\s*format\(['"]woff2['"]\)/)?.[0]
      if (!woff2) throw new Error('woff2-icons: the openicons @font-face no longer lists a woff2 source')
      for (const d of sources.slice(0, -1)) d.remove()
      sources.at(-1)!.value = woff2
    })
    // Without this, a renamed font family would ship the 800 KB again, unnoticed.
    if (!found && /openicons/.test(root.source?.input.file ?? '')) throw new Error('woff2-icons: no openicons @font-face found in the icon stylesheet')
  },
}

export default defineConfig(({ mode }) => ({
  // Locale JSON is precompiled at build time; the runtime-only vue-i18n build never needs eval, nor its message compiler.
  // public/ holds only the release-time THIRD_PARTY_LICENSES.txt (scripts/third-party-licenses.mjs); the port page needs none.
  publicDir: mode === 'port' ? false : 'public',
  plugins: [vue(), VueI18nPlugin({ include: resolve(import.meta.dirname, 'src/locales/**'), dropMessageCompiler: true }), devServer(), noPrototype],
  worker: { plugins: () => [noPrototypeInWorkers] },
  server: {
    port: 5173,
    strictPort: true,
    // Replaced by devServer(): only the null origin, and never on /api, /ws, /templates, /sounds or /music.
    cors: false,
    proxy: hostProxy(devDataDir()),
    fs: {
      // Vite's defaults (this list replaces them; dev-server.test.ts keeps it a superset) plus Cargo's target folder:
      // the dev data folder (settings, logs, WebView2 profile) is inside it, and the null origin may read what Vite serves.
      // A DEV_DATA_DIR elsewhere is denied too.
      deny: [
        '.env',
        '.env.*',
        '*.{crt,pem,key,p12,pfx,cer,der}',
        '.npmrc',
        '.yarnrc.yml',
        '**/.git/**',
        '**/target/**',
        ...devDataDeny(),
      ],
    },
  },
  // Every dev page, incl. the E2E harness: with build inputs set, Vite would scan only those at startup and reload
  // all open pages when another page brings a new dependency ("optimized dependencies changed").
  optimizeDeps: {
    entries: [
      'admin/index.html',
      'overlay/chat/index.html',
      'overlay/alerts/index.html',
      'overlay/checkin/index.html',
      'overlay/sound/index.html',
      'overlay/bgm/index.html',
      'overlay/counter/index.html',
      'overlay/marathon/index.html',
      'overlay/break/index.html',
      'overlay/warnings/index.html',
      'overlay/leaderboard/index.html',
      'overlay/songs/index.html',
      'overlay/mic-avatar/index.html',
      'overlay/credits/index.html',
      'overlay/clip/index.html',
      'overlay/polls/index.html',
      'overlay/chat-window/index.html',
      'port/index.html',
      'console/index.html',
      'e2e/harness/index.html',
    ],
  },
  // Vitest hands a test an empty string for CSS, also with ?raw: themes.test.ts reads the admin stylesheet.
  // A fixed time zone, so local times read the same on every machine and in CI.
  test: { setupFiles: ['src/testSetup.ts'], css: { include: /admin\/style\.css/ }, env: { TZ: 'Asia/Taipei' } },
  // `--mode port` builds only the small port-change page into Tauri's frontendDist.
  build:
    mode === 'port'
      ? { outDir: 'dist-port', rollupOptions: { input: resolve(import.meta.dirname, 'port/index.html') } }
      : {
          rollupOptions: {
            input: {
              admin: resolve(import.meta.dirname, 'admin/index.html'),
              // The remote console page, served only by the console listener (crates/host/src/console.rs).
              console: resolve(import.meta.dirname, 'console/index.html'),
              'overlay-chat': resolve(import.meta.dirname, 'overlay/chat/index.html'),
              'overlay-alerts': resolve(import.meta.dirname, 'overlay/alerts/index.html'),
              'overlay-checkin': resolve(import.meta.dirname, 'overlay/checkin/index.html'),
              'overlay-sound': resolve(import.meta.dirname, 'overlay/sound/index.html'),
              'overlay-bgm': resolve(import.meta.dirname, 'overlay/bgm/index.html'),
              'overlay-counter': resolve(import.meta.dirname, 'overlay/counter/index.html'),
              'overlay-marathon': resolve(import.meta.dirname, 'overlay/marathon/index.html'),
              'overlay-break': resolve(import.meta.dirname, 'overlay/break/index.html'),
              'overlay-warnings': resolve(import.meta.dirname, 'overlay/warnings/index.html'),
              'overlay-leaderboard': resolve(import.meta.dirname, 'overlay/leaderboard/index.html'),
              'overlay-songs': resolve(import.meta.dirname, 'overlay/songs/index.html'),
              'overlay-mic-avatar': resolve(import.meta.dirname, 'overlay/mic-avatar/index.html'),
              'overlay-credits': resolve(import.meta.dirname, 'overlay/credits/index.html'),
              'overlay-clip': resolve(import.meta.dirname, 'overlay/clip/index.html'),
              'overlay-polls': resolve(import.meta.dirname, 'overlay/polls/index.html'),
              'overlay-chat-window': resolve(import.meta.dirname, 'overlay/chat-window/index.html'),
            },
          },
        },
}))
