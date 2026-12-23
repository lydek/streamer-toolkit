// Standalone UI parity, multi-viewport layout, and objective UX friction audit comparing the Vue 3 prototype
// (`apps/web/prototype/`) against the real admin app (`apps/web/src/admin/`).
// Usage:
//   pnpm audit:ui
//   node apps/web/prototype/audit.mjs [--out docs/archive/ui-parity-audit-report.md] [--json path] [--routes /,/alerts] [--modern-web]
//   --modern-web also runs the static legacy-scan of modern-web-guidance@1.0.5 (Apache-2.0) via pnpx.
import { spawnSync } from 'node:child_process'
import { parseArgs } from 'node:util'
import { existsSync, mkdirSync, readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { chromium } from '@playwright/test'
import { createServer } from 'vite'
import { mockAdmin } from '../e2e/fixtures.ts'
import { AUDIT_VIEWPORTS, collectLayoutIssues, collectPageStructure } from '../e2e/layoutChecks.ts'

const here = import.meta.dirname
const web = resolve(here, '..')
const repo = resolve(web, '../..')

// Strict: a missing value or an unknown flag stops here instead of becoming a file name.
const { values: args } = parseArgs({
  options: {
    out: { type: 'string', default: 'docs/archive/ui-parity-audit-report.md' },
    json: { type: 'string' },
    routes: { type: 'string' },
    'modern-web': { type: 'boolean', default: false },
  },
})
for (const name of ['out', 'json', 'routes']) {
  if (args[name]?.startsWith('-')) throw new Error(`--${name} needs a value, not ${args[name]}`)
}

const outPath = resolve(repo, args.out)
const jsonPath = args.json ? resolve(repo, args.json) : undefined
const filterRoutes = args.routes?.split(',').map((s) => s.trim()).filter(Boolean)

const concrete = (route) => route.replace(/:\w+\(([^|)]+)[^)]*\)/g, '$1')

/** Discovers prototype page folders, their routes, and their copied files. */
function readPrototypeMeta() {
  const dir = resolve(here, 'pages')
  const byRoute = new Map()
  const folders = []
  for (const name of existsSync(dir) ? readdirSync(dir) : []) {
    const file = resolve(dir, name, 'page.json')
    if (!existsSync(file)) continue
    const meta = JSON.parse(readFileSync(file, 'utf8'))
    const copies = Object.keys(meta.copies ?? {})
    folders.push({ name, route: meta.route ?? null, copies })
    if (meta.route) {
      const m = /^\/settings\/:section\(([^)]+)\)$/.exec(meta.route)
      const expanded = m ? m[1].split('|').map((s) => `/settings/${s}`) : [concrete(meta.route)]
      for (const r of expanded) byRoute.set(r, { name, copies })
    }
  }
  return { byRoute, folders }
}

/** Discovers built routes from `src/admin/router.ts`. */
function readAppRoutes() {
  const src = readFileSync(resolve(web, 'src/admin/router.ts'), 'utf8')
  const built = []
  for (const m of src.matchAll(/\{\s*path:\s*'([^']+)'[^}]*component:/g)) {
    const p = m[1]
    if (p.includes('*')) continue
    const sec = /^\/settings\/:section\(([^)]+)\)$/.exec(p)
    if (sec) built.push(...sec[1].split('|').map((s) => `/settings/${s}`))
    else built.push(p)
  }
  return { built: [...new Set(built)] }
}

const ALL_MODULES = [
  'alerts', 'avatar', 'bgm', 'bot', 'chat', 'chat-filter', 'checkin', 'clips', 'counter', 'marathon',
  'media', 'mic-avatar', 'mixer', 'polls', 'raids', 'redemption', 'rewards', 'roles', 'scene',
  'screen-tools', 'singing-booth', 'songs', 'sound', 'stream-info', 'viewers', 'warnings',
].map((id) => ({ id, enabled: true, closed: false }))

const ALL_SCOPES = [
  'user:read:chat', 'moderator:read:followers', 'channel:read:subscriptions', 'channel:read:redemptions',
  'bits:read', 'channel:manage:broadcast', 'channel:manage:polls', 'channel:manage:predictions',
  'channel:manage:redemptions', 'channel:read:vips', 'moderation:read', 'moderator:manage:chat_messages',
  'moderator:manage:banned_users', 'moderator:manage:shoutouts', 'channel:manage:raids',
  'user:read:follows', 'user:write:chat',
]

/** Installs a rich mock on the App page so every built page renders real content instead of FeatureOffPage or errors. */
async function installAppMock(page) {
  const obsState = {
    scene: 'Game',
    scenes: [
      {
        name: 'Game',
        items: [
          { id: 1, source: '特效 Overlay', kind: 'browser_source', enabled: true, locked: false, x: 0, y: 0, width: 1920, height: 1080 },
          { id: 2, source: 'Mic', kind: 'wasapi_input_capture', enabled: true, locked: false },
        ],
      },
      { name: 'Opening', items: [] },
    ],
    inputs: [
      { name: 'Mic', global: true, scenes: [], volumeDb: -3, muted: false, monitor: 'off' },
      { name: 'Game audio', global: false, scenes: ['Game'], volumeDb: -6, muted: false, monitor: 'off' },
    ],
    streaming: true,
    recording: false,
  }

  const overview = {
    client_id: 'a1b2c3d4e5f6g7h8',
    eventsub_connected: true,
    irc_connected: true,
    scopes: ALL_SCOPES,
    chat_missed_writes: null,
    chat_write_delayed: null,
    status: { state: 'signed_in', user_id: '1', login: 'streamer_demo' },
  }

  // The E2E mock: kept in step with the API by the E2E suite, so a page error here is the page, not the mock. Its
  // HTTP answers match the snapshot below: signed in, OBS connected.
  await mockAdmin(page, {
    modules: ALL_MODULES,
    overview,
    obs: { host: '127.0.0.1', port: 4455, password_set: true, status: { state: 'connected', reason: null } },
  })

  // Built-in template files, served from the source tree; everything else falls through to the E2E mock.
  await page.route(/\/templates\//, (route) => {
    const url = new URL(route.request().url())
    if (url.pathname.startsWith('/templates/')) {
      const m = /^\/templates\/built-in\/(chat|alerts)\/([a-z]+)\/(template\.html|style\.css)$/.exec(url.pathname)
      const file = m && resolve(web, 'src/overlay', m[1], 'templates', m[2], m[3])
      if (file && existsSync(file)) {
        return route.fulfill({
          status: 200,
          contentType: file.endsWith('.css') ? 'text/css; charset=utf-8' : 'text/html; charset=utf-8',
          // As the Host sends it: the sandboxed preview iframe fetches these from a null origin.
          headers: { 'Access-Control-Allow-Origin': '*' },
          body: readFileSync(file, 'utf8'),
        })
      }
      return route.fulfill({ status: 404, body: '' })
    }
    return route.fallback()
  })

  const snapshot = {
    type: 'snapshot',
    version: 1,
    seq: 1,
    payload: {
      'twitch.status': [{ id: 't1', type: 'twitch.status', version: 1, seq: 1, occurredAt: '', source: 'system', payload: overview }],
      'obs.status': [{ id: 'os1', type: 'obs.status', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: { state: 'connected', reason: null } }],
      'obs.state': [{ id: 'o1', type: 'obs.state', version: 1, seq: 1, occurredAt: '', source: 'obs', payload: obsState }],
      'stream.status': [{ id: 's1', type: 'stream.status', version: 1, seq: 1, occurredAt: '', source: 'system', payload: { state: 'live', startedAt: new Date(Date.now() - 3600_000).toISOString(), viewers: 42 } }],
      'chat.message': [],
      'presentation.queue': [],
      'bgm.player': [],
      'counter.values': [],
      'counter.marathon': [],
      'screen.break': [],
      'screen.warnings': [],
      'screen.appearance': [],
      'clip.state': [],
      'leaderboard.update': [],
      'twitch.contest': [],
      'songs.queue': [],
    },
  }
  await page.routeWebSocket(/\/ws\/admin$/, (ws) => ws.send(JSON.stringify(snapshot)))
}

/** Normalizes digits/counts to separate real structural diffs from mock-data count differences. */
const norm = (s) => s.replace(/\d+(?:,\d+)*/g, '#').replace(/\s+/g, ' ').trim()

function diffStructures(proto, app) {
  const diffs = []
  if (norm(proto.h1) !== norm(app.h1)) diffs.push(`標題不同：原型「${proto.h1}」 vs 前端「${app.h1}」`)
  if (norm(proto.subtitle) !== norm(app.subtitle) && (proto.subtitle || app.subtitle)) {
    diffs.push(`副標不同：原型「${proto.subtitle || '（無）'}」 vs 前端「${app.subtitle || '（無）'}」`)
  }

  const pHead = new Set(proto.headings.map(norm))
  const aHead = new Set(app.headings.map(norm))
  const onlyPHead = [...pHead].filter((h) => !aHead.has(h))
  const onlyAHead = [...aHead].filter((h) => !pHead.has(h))
  if (onlyPHead.length) diffs.push(`原型多出區塊標題：${onlyPHead.slice(0, 5).join('、')}`)
  if (onlyAHead.length) diffs.push(`前端多出區塊標題：${onlyAHead.slice(0, 5).join('、')}`)

  const pTh = new Set(proto.tableHeaders.map(norm))
  const aTh = new Set(app.tableHeaders.map(norm))
  const onlyPTh = [...pTh].filter((h) => !aTh.has(h))
  const onlyATh = [...aTh].filter((h) => !pTh.has(h))
  if (onlyPTh.length) diffs.push(`原型多出表頭：${onlyPTh.join('、')}`)
  if (onlyATh.length) diffs.push(`前端多出表頭：${onlyATh.join('、')}`)

  const key = (c) => `${c.role}:${norm(c.name)}`
  const pCtrls = new Set(proto.controls.map(key))
  const aCtrls = new Set(app.controls.map(key))
  const onlyPC = [...pCtrls].filter((c) => !aCtrls.has(c))
  const onlyAC = [...aCtrls].filter((c) => !pCtrls.has(c))
  if (onlyPC.length) diffs.push(`原型多出互動元件 (${onlyPC.length})：${onlyPC.slice(0, 6).join('、')}${onlyPC.length > 6 ? '…' : ''}`)
  if (onlyAC.length) diffs.push(`前端多出互動元件 (${onlyAC.length})：${onlyAC.slice(0, 6).join('、')}${onlyAC.length > 6 ? '…' : ''}`)

  return diffs
}

/** Whether a layout check found anything. */
const hasLayoutIssues = (issues) =>
  issues.overflow ||
  issues.collapsed.length > 0 ||
  issues.clipped.length > 0 ||
  issues.wrappedButtons.length > 0 ||
  issues.obscured.length > 0

async function visitAndInspect(page, origin, route, viewports) {
  const errors = []
  const onErr = (e) => errors.push(e.message.split('\n')[0])
  page.on('pageerror', onErr)
  // A page that catches its own load failure shows no error, only less content: an API call with no mock counts as one.
  const onRes = (r) => {
    const url = new URL(r.url())
    if (r.status() === 404 && url.pathname.startsWith('/api/')) errors.push(`API 沒有 mock：${r.request().method()} ${url.pathname}`)
  }
  page.on('response', onRes)
  try {
    // Loaded again at each size, as in the layout E2E: some parts read the window size only when they mount.
    const load = async (width, height) => {
      await page.setViewportSize({ width, height })
      await page.goto('about:blank')
      await page.goto(`${origin}/admin${route}`, { waitUntil: 'domcontentloaded', timeout: 15_000 })
      // A blank page with no error would otherwise be measured as body and reported clean.
      await page
        .locator('main')
        .first()
        .waitFor({ timeout: 10_000 })
        .catch(() => errors.push(`沒有 <main>（${width}×${height}）`))
      await page.waitForTimeout(300)
    }
    let structure
    const layoutByViewport = []
    let mobileTouchTargets = []
    for (const [width, height] of viewports) {
      await load(width, height)
      if (width === 1280 && height === 720) structure = await collectPageStructure(page)
      const issues = await collectLayoutIssues(page)
      if (hasLayoutIssues(issues)) layoutByViewport.push({ size: `${width}x${height}`, ...issues })
      if (width === 390) {
        const mobileStruct = await collectPageStructure(page)
        mobileTouchTargets = mobileStruct.friction.smallTouchTargets
      }
    }
    if (!structure) {
      await load(1280, 720)
      structure = await collectPageStructure(page)
    }
    structure.friction.smallTouchTargets = mobileTouchTargets
    return { structure, layoutByViewport, errors: [...new Set(errors)] }
  } finally {
    page.off('pageerror', onErr)
    page.off('response', onRes)
  }
}

async function inspectHomeDrawers(page, origin) {
  const results = []
  await page.setViewportSize({ width: 1280, height: 720 })
  await page.goto('about:blank')
  await page.goto(`${origin}/admin/`, { waitUntil: 'domcontentloaded', timeout: 15_000 })
  const tiles = await page
    .waitForSelector('button[data-drawer-tile]', { timeout: 10_000 })
    .then(() => page.$$eval('button[data-drawer-tile]', (bs) => bs.map((b) => b.dataset.drawerTile)))
    .catch(() => [])
  if (tiles.length === 0) results.push({ id: '(home)', error: '找不到抽屜磁磚', layout: [], friction: null })
  for (const id of tiles) {
    await page.setViewportSize({ width: 1280, height: 720 })
    await page.click(`button[data-drawer-tile="${id}"]`)
    const ok = await page.waitForSelector('[data-drawer-close]', { state: 'visible', timeout: 5000 }).then(() => true, () => false)
    if (!ok) {
      results.push({ id, error: '無法開啟抽屜', layout: [], friction: null })
      continue
    }
    await page.waitForTimeout(180)
    // Every drawer keeps an empty, hidden aside and a closed dialog mounted; only the open one's counts.
    const drawerSel = 'dialog.drawer-dialog[open], aside.drawer-aside:not([hidden])'
    const struct = await collectPageStructure(page, drawerSel)
    const layout = []
    for (const [width, height] of [[1280, 720], [390, 844]]) {
      await page.setViewportSize({ width, height })
      await page.waitForTimeout(150)
      const issues = await collectLayoutIssues(page, drawerSel)
      if (hasLayoutIssues(issues)) layout.push({ size: `${width}x${height}`, ...issues })
    }
    await page.setViewportSize({ width: 1280, height: 720 })
    await page.click('[data-drawer-close]').catch(() => {})
    await page.waitForSelector('[data-drawer-close]', { state: 'detached', timeout: 5000 }).catch(() => {})
    results.push({ id, error: null, layout, friction: struct.friction })
  }
  return results
}

/** One layout check's findings as report text. */
function layoutText(item) {
  const parts = []
  if (item.overflow) parts.push(`水平溢出 +${item.overflowPx}px`)
  if (item.collapsed.length) parts.push(`塌陷: ${item.collapsed.slice(0, 3).join(', ')}`)
  if (item.clipped.length) parts.push(`裁切: ${item.clipped.slice(0, 3).join(', ')}`)
  if (item.wrappedButtons.length) parts.push(`按鈕換行: ${item.wrappedButtons.slice(0, 3).join(', ')}`)
  if (item.obscured.length) parts.push(`被遮擋: ${item.obscured.slice(0, 3).join(', ')}`)
  return parts.join('；')
}

function formatReport(data) {
  const lines = []
  lines.push('# Prototype vs 前端 UI 落差、多尺寸跑版與 UX 摩擦巡檢報告')
  lines.push('')
  lines.push(`- 產出時間：${data.generatedAt}`)
  lines.push(`- 檢查路由數：${data.routes.length}（測試尺寸：${AUDIT_VIEWPORTS.map(([w, h]) => `${w}×${h}`).join('、')}）`)
  lines.push(`- 頁面錯誤路由：${data.summary.errorRoutes}`)
  lines.push(`- 結構落差路由：${data.summary.parityDiffRoutes}｜Prototype 跑版路由：${data.summary.protoLayoutRoutes}｜前端跑版路由：${data.summary.appLayoutRoutes}｜UX 摩擦候選：${data.summary.uxCandidateRoutes}`)
  lines.push('')

  // A page error usually means a mock that no longer matches the API; that route's other findings are not reliable.
  const errorRows = data.routes.filter((r) => r.protoErrors.length + r.appErrors.length > 0)
  if (errorRows.length) {
    lines.push('## 頁面錯誤與缺少的 mock（這些路由的其他結果不可信）')
    for (const r of errorRows) {
      for (const e of r.protoErrors) lines.push(`- \`${r.route}\` Prototype：${e}`)
      for (const e of r.appErrors) lines.push(`- \`${r.route}\` 前端：${e}`)
    }
    lines.push('')
  }

  lines.push('## 1. 路由覆蓋與原型獨立覆寫')
  lines.push(`- 僅存在於 Prototype（尚未實作或待對應）：${data.routeCoverage.protoOnly.length ? data.routeCoverage.protoOnly.map((r) => `\`${r}\``).join('、') : '無'}`)
  lines.push(`- 僅存在於前端（Prototype 無獨立資料夾）：${data.routeCoverage.appOnly.length ? data.routeCoverage.appOnly.map((r) => `\`${r}\``).join('、') : '無'}`)
  lines.push(`- Prototype 覆寫頁面數（` + '`page.json` 有 `copies`' + `）：${data.routeCoverage.withCopies.length}`)
  lines.push('')

  lines.push('## 2. Prototype vs 前端結構落差（1280×720）')
  const parityRows = data.routes.filter((r) => r.parityDiffs.length > 0)
  if (!parityRows.length) {
    lines.push('無結構落差。')
  } else {
    for (const r of parityRows) {
      lines.push(`### \`${r.route}\`${r.protoCopies.length ? `（原型覆寫：${r.protoCopies.join(', ')}）` : ''}`)
      for (const d of r.parityDiffs) lines.push(`- ${d}`)
    }
  }
  lines.push('')

  lines.push('## 3. 多尺寸跑版問題（Prototype 與前端）')
  const layoutRows = data.routes.filter((r) => r.protoLayout.length > 0 || r.appLayout.length > 0)
  if (!layoutRows.length) {
    lines.push('所有尺寸皆無溢出、塌陷、裁切、異常斷行或遮擋。')
  } else {
    for (const r of layoutRows) {
      lines.push(`### \`${r.route}\``)
      const fmt = (side, list) => {
        for (const item of list) lines.push(`- **${side} @ ${item.size}**：${layoutText(item)}`)
      }
      fmt('Prototype', r.protoLayout)
      fmt('前端', r.appLayout)
    }
  }
  lines.push('')

  lines.push('## 4. 首頁抽屜多尺寸檢查（Prototype）')
  const badDrawers = data.drawers.filter((d) => d.error || d.layout.length > 0)
  if (!data.drawers.length) {
    lines.push('未檢查（指定了 --routes）。')
  } else if (!badDrawers.length) {
    lines.push(`共檢查 ${data.drawers.length} 個抽屜，1280×720 與 390×844 皆無跑版。`)
  } else {
    for (const d of badDrawers) {
      if (d.error) lines.push(`- \`${d.id}\`：${d.error}`)
      for (const item of d.layout) lines.push(`- \`${d.id}\` @ ${item.size}：${layoutText(item)}`)
    }
  }
  lines.push('')

  lines.push('## 5. 操作可簡化／UX 摩擦候選（客觀指標，供人工複查）')
  const uxRows = data.routes.filter((r) => r.uxSignals.length > 0)
  if (!uxRows.length) {
    lines.push('無明顯高摩擦指標。')
  } else {
    for (const r of uxRows) {
      lines.push(`### \`${r.route}\``)
      for (const s of r.uxSignals) lines.push(`- ${s}`)
    }
  }
  lines.push('')

  lines.push('## 6. 現代瀏覽器設計指南檢查（Modern Web Guidance）')
  const mwRows = data.routes.filter((r) => r.modernWebSignals.length > 0)
  if (!mwRows.length) {
    lines.push('執行期 DOM 檢查（語意按鈕、控制項無障礙名稱、表單 label、圖片 alt、標題層級、原生 switch）無異常。')
  } else {
    lines.push('### 執行期 DOM 檢查')
    for (const r of mwRows) {
      lines.push(`- \`${r.route}\`：${r.modernWebSignals.join('；')}`)
    }
  }
  if (data.modernWebStatic) {
    lines.push('')
    lines.push(`### 靜態掃描（\`modern-web-guidance legacy-scan apps/web/src\`，掃描 ${data.modernWebStatic.scannedFileCount} 檔）`)
    if (!data.modernWebStatic.findings.length) {
      lines.push('無舊寫法警示。')
    } else {
      for (const f of data.modernWebStatic.findings) {
        lines.push(`- \`${f.file}:${f.line}\`（${f.ruleId}）：${f.message}`)
      }
    }
  }
  lines.push('')
  return lines.join('\n')
}

function summarizeModernWeb(side, m) {
  const out = []
  if (m.clickableNonButtons.length) out.push(`[${side}] 非原生按鈕 (role=button)：${m.clickableNonButtons.join('、')}`)
  if (m.namelessControls.length) out.push(`[${side}] 缺少無障礙名稱的按鈕/連結：${m.namelessControls.join('、')}`)
  if (m.unlabelledInputs.length) out.push(`[${side}] 缺少 label 的表單欄位：${m.unlabelledInputs.join('、')}`)
  if (m.missingImgAlt > 0) out.push(`[${side}] ${m.missingImgAlt} 張圖片缺少 alt`)
  if (m.nonNativeSwitch > 0) out.push(`[${side}] ${m.nonNativeSwitch} 個 checkbox[role=switch] 未使用原生 switch 屬性`)
  if (m.headingSkips.length) out.push(`[${side}] 標題跳階：${m.headingSkips.join('、')}`)
  return out
}

function runModernWebStaticScan() {
  // Opt-in: it downloads and runs a package from npm that is not in the lockfile. Pinned so every run checks the same rules.
  if (!args['modern-web']) return null
  // One command string: Node 24 deprecates args together with `shell` (DEP0190), and Windows needs the shell for pnpx.cmd.
  const res = spawnSync('pnpx modern-web-guidance@1.0.5 legacy-scan apps/web/src --json', {
    cwd: repo,
    encoding: 'utf8',
    timeout: 60_000,
    shell: true,
  })
  if (res.status !== 0 || !res.stdout) {
    const why = res.error?.message || res.stderr?.trim() || `exit ${res.status}`
    console.warn(`modern-web-guidance legacy-scan failed (${why}); the report has no static scan.`)
    return null
  }
  const start = res.stdout.indexOf('{')
  if (start < 0) {
    console.warn('modern-web-guidance legacy-scan printed no JSON; the report has no static scan.')
    return null
  }
  try {
    const parsed = JSON.parse(res.stdout.slice(start))
    const findings = []
    for (const g of parsed.guides ?? []) {
      for (const r of g.rules ?? []) {
        for (const f of r.findings ?? []) findings.push({ ruleId: r.ruleId, file: f.file, line: f.line, message: f.message })
      }
    }
    return { scannedFileCount: parsed.scannedFileCount ?? 0, findings }
  } catch (e) {
    console.warn(`modern-web-guidance legacy-scan JSON unreadable (${e.message}); the report has no static scan.`)
    return null
  }
}

function summarizeUx(side, f) {
  const out = []
  if (f.duplicateHeadings.length) out.push(`[${side}] 重複標題：${f.duplicateHeadings.join('、')}`)
  if (f.unexplainedDisabled.length) out.push(`[${side}] 停用按鈕無說明 (${f.unexplainedDisabled.length})：${f.unexplainedDisabled.slice(0, 5).join('、')}`)
  if (f.crowdedRows.length) out.push(`[${side}] 單列操作鈕過多 (≥4)：${f.crowdedRows.join('；')}`)
  if (f.inputCount > 15) out.push(`[${side}] 表單欄位偏多：共 ${f.inputCount} 個輸入元件（可評估分組或摺疊）`)
  if (f.buttonCount > 24) out.push(`[${side}] 同頁按鈕偏多：共 ${f.buttonCount} 個按鈕`)
  if (f.smallTouchTargets.length) out.push(`[${side}] 手機觸控目標偏小 (<32px)：${f.smallTouchTargets.slice(0, 4).join('、')}`)
  if (f.longDescriptions.length) out.push(`[${side}] 說明文字偏長 (>90字)：${f.longDescriptions.slice(0, 2).join('；')}`)
  return out
}

const protoMeta = readPrototypeMeta()
const appRoutes = readAppRoutes()

const protoOnly = [...protoMeta.byRoute.keys()].filter((r) => !appRoutes.built.includes(r))
// Prototype-only routes have no app side to compare with, but their layout is checked all the same.
const everyRoute = [...appRoutes.built, ...protoOnly]
if (filterRoutes) {
  const unknown = filterRoutes.filter((r) => !everyRoute.includes(r))
  if (filterRoutes.length === 0) throw new Error('--routes lists no route')
  if (unknown.length) throw new Error(`--routes has routes neither side has: ${unknown.join(', ')}`)
}
const checked = everyRoute.filter((r) => !filterRoutes || filterRoutes.includes(r))
const appOnly = appRoutes.built.filter((r) => !protoMeta.byRoute.has(r))

// Whatever started is closed again, also when a later start fails, so a failed run never hangs on a server.
const closers = []
const closeAll = () => Promise.allSettled(closers.reverse().map((close) => close()))
let protoOrigin, appOrigin, browser
try {
  const protoServer = await createServer({
    configFile: resolve(here, 'vite.config.ts'),
    server: { host: '127.0.0.1', port: 0, strictPort: false },
    logLevel: 'error',
  })
  closers.push(() => protoServer.close())
  const appServer = await createServer({
    root: web,
    configFile: resolve(web, 'vite.config.ts'),
    mode: 'e2e',
    server: { host: '127.0.0.1', port: 0, strictPort: false },
    logLevel: 'error',
  })
  closers.push(() => appServer.close())
  await protoServer.listen()
  await appServer.listen()
  protoOrigin = protoServer.resolvedUrls.local[0].replace(/\/$/, '')
  appOrigin = appServer.resolvedUrls.local[0].replace(/\/$/, '')
  browser = await chromium.launch()
  closers.push(() => browser.close())
} catch (e) {
  await closeAll()
  throw e
}
console.log(`audit: servers ready (proto=${protoOrigin}, app=${appOrigin}), checking ${checked.length} routes...`)

try {
  const protoCtx = await browser.newContext({ locale: 'zh-TW' })
  const appCtx = await browser.newContext({ locale: 'zh-TW' })
  const protoPage = await protoCtx.newPage()
  const appPage = await appCtx.newPage()
  await installAppMock(appPage)

  const routes = []
  for (const route of checked) {
    const [p, a] = await Promise.all([
      visitAndInspect(protoPage, protoOrigin, route, AUDIT_VIEWPORTS),
      protoOnly.includes(route) ? null : visitAndInspect(appPage, appOrigin, route, AUDIT_VIEWPORTS),
    ])
    const parityDiffs = a ? diffStructures(p.structure, a.structure) : []
    const uxSignals = [...summarizeUx('Prototype', p.structure.friction), ...(a ? summarizeUx('前端', a.structure.friction) : [])]
    const modernWebSignals = [
      ...summarizeModernWeb('Prototype', p.structure.modernWeb),
      ...(a ? summarizeModernWeb('前端', a.structure.modernWeb) : []),
    ]
    routes.push({
      route,
      protoCopies: protoMeta.byRoute.get(route)?.copies ?? [],
      parityDiffs,
      protoLayout: p.layoutByViewport,
      appLayout: a?.layoutByViewport ?? [],
      protoErrors: p.errors,
      appErrors: a?.errors ?? [],
      uxSignals,
      modernWebSignals,
    })
  }

  const drawers = filterRoutes ? [] : await inspectHomeDrawers(protoPage, protoOrigin)
  const modernWebStatic = runModernWebStaticScan()

  const report = {
    generatedAt: new Date().toISOString(),
    routeCoverage: {
      protoOnly,
      appOnly,
      withCopies: protoMeta.folders.filter((f) => f.copies.length > 0).map((f) => `${f.name} (${f.copies.length})`),
    },
    summary: {
      totalRoutes: routes.length,
      errorRoutes: routes.filter((r) => r.protoErrors.length + r.appErrors.length > 0).length,
      parityDiffRoutes: routes.filter((r) => r.parityDiffs.length > 0).length,
      protoLayoutRoutes: routes.filter((r) => r.protoLayout.length > 0).length,
      appLayoutRoutes: routes.filter((r) => r.appLayout.length > 0).length,
      uxCandidateRoutes: routes.filter((r) => r.uxSignals.length > 0).length,
      modernWebRoutes: routes.filter((r) => r.modernWebSignals.length > 0).length,
      drawersChecked: drawers.length,
      drawerIssues: drawers.filter((d) => d.error || d.layout.length > 0).length,
    },
    routes,
    drawers,
    modernWebStatic,
  }

  mkdirSync(dirname(outPath), { recursive: true })
  writeFileSync(outPath, formatReport(report), 'utf8')
  if (jsonPath) {
    mkdirSync(dirname(jsonPath), { recursive: true })
    writeFileSync(jsonPath, `${JSON.stringify(report, null, 2)}\n`, 'utf8')
  }

  console.log(`audit ok: ${report.summary.totalRoutes} routes, ${report.summary.drawersChecked} drawers`)
  console.log(
    `  page errors: ${report.summary.errorRoutes} | parity diffs: ${report.summary.parityDiffRoutes} | proto layout: ${report.summary.protoLayoutRoutes} | app layout: ${report.summary.appLayoutRoutes} | ux candidates: ${report.summary.uxCandidateRoutes}`,
  )
  console.log(`  report: ${outPath}`)
} finally {
  await closeAll()
}
