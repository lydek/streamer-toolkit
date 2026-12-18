/*
 * The app bar's group tabs (docs/decisions.md 管理 UI 版面), three levels: groups in the bar; a group's categories in
 * the second row (a group without categories lists its pages there instead); a category's pages as a row under the
 * page title, shown only when it has more than one. Settings is not a tab (it sits behind the gear button), and
 * neither is any route not listed here.
 *
 * Every screen of the design is listed (docs/scope.md 階段 0); a page marked `soon` is not built yet and shows the
 * coming-soon page (`pages.<id>` holds its name and one-line description). `tile` marks the page a coming-soon
 * feature's home tile opens.
 */

export interface TabPage {
  path: string
  /** i18n key of the page name, also its full page's title. */
  label: string
  /** A built page's icon, beside its full page's title. */
  icon?: string
  /** The page header icon's color (prototype `section#view-* .badge-icon`), over its home tile's. */
  tint?: string
  /** Not built yet: the route shows the coming-soon page. */
  soon?: { id: string; icon: string; tile?: boolean }
  /** i18n key of a shorter name in the page row, where the full name would repeat the category's. */
  tabLabel?: string
}

export interface TabCategory {
  /** `nav.categories.<id>` holds its name. */
  id: string
  /** Beside its name in the second row. */
  icon: string
  pages: TabPage[]
}

export interface TabGroup {
  id: string
  icon: string
  /** Every page of the group in order (its categories' pages, when it has categories). */
  pages: TabPage[]
  /** The second row; absent: the second row lists the pages. */
  categories?: TabCategory[]
}

const soon = (path: string, id: string, icon: string, tile = false): TabPage => ({
  path,
  label: `pages.${id}.name`,
  soon: { id, icon, tile },
})
const grouped = (id: string, icon: string, categories: TabCategory[]): TabGroup => ({
  id,
  icon,
  categories,
  pages: categories.flatMap((c) => c.pages),
})

export const GROUPS: TabGroup[] = [
  {
    id: 'home',
    icon: 'pi pi-home',
    pages: [
      { path: '/', label: 'nav.groups.home' },
      { path: '/stream-info', label: 'pages.streamInfo.name', icon: 'pi pi-video', tint: 'red' },
      { path: '/rehearsal', label: 'pages.rehearsal.name', icon: 'pi pi-play-circle', tint: 'green' },
    ],
  },
  {
    id: 'song',
    icon: 'pi pi-microphone',
    pages: [
      { path: '/songs', label: 'pages.songs.name', icon: 'pi pi-microphone', tint: 'primary' },
      { path: '/song-list', label: 'pages.songList.name', icon: 'pi pi-book', tint: 'primary' },
      { path: '/song-rules', label: 'pages.songRules.name', icon: 'pi pi-sliders-h', tint: 'primary' },
      { path: '/singing-booth', label: 'pages.singingBooth.name', icon: 'pi pi-microphone', tint: 'primary' },
    ],
  },
  grouped('chat', 'pi pi-comments', [
    {
      id: 'chatroom',
      icon: 'pi pi-comments',
      pages: [
        { path: '/chat-log', label: 'pages.chatLog.name', icon: 'pi pi-comments', tint: 'blue' },
        { path: '/chat', label: 'pages.chatTemplates.name', icon: 'pi pi-palette', tint: 'blue' },
        { path: '/chat-window', label: 'pages.chatWindow.name', icon: 'pi pi-window-maximize', tint: 'blue' },
        { path: '/chat-filter', label: 'pages.chatFilter.name', icon: 'pi pi-shield', tint: 'red' },
        { path: '/chat-filter-log', label: 'pages.chatFilterLog.name', icon: 'pi pi-history', tint: 'red' },
      ],
    },
    {
      id: 'bot',
      icon: 'pi pi-reply',
      pages: [
        { path: '/commands', label: 'pages.commands.name', icon: 'pi pi-reply', tint: 'green' },
        { path: '/commands-other', label: 'pages.commandsOther.name', icon: 'pi pi-list', tint: 'green' },
        { path: '/timers', label: 'pages.timers.name', icon: 'pi pi-clock', tint: 'green' },
        { path: '/greetings', label: 'pages.greetings.name', icon: 'pi pi-heart', tint: 'green' },
      ],
    },
  ]),
  grouped('interact', 'pi pi-bolt', [
    {
      id: 'alerts',
      icon: 'pi pi-bell',
      pages: [
        { path: '/alerts', label: 'modules.names.alerts', icon: 'pi pi-bell', tint: 'yellow', tabLabel: 'nav.pageTabs.alertTemplates' },
        { path: '/alert-events', label: 'pages.alertEvents.name', icon: 'pi pi-list', tint: 'yellow' },
        { path: '/alert-log', label: 'pages.alertLog.name', icon: 'pi pi-history', tint: 'yellow' },
      ],
    },
    {
      id: 'checkin',
      icon: 'pi pi-check-square',
      pages: [
        { path: '/checkin', label: 'modules.names.checkin', icon: 'pi pi-check-square', tint: 'green', tabLabel: 'nav.pageTabs.checkin' },
        { path: '/card-style', label: 'pages.cardStyle.name', icon: 'pi pi-palette', tint: 'green' },
        { path: '/checkin-rules', label: 'pages.checkinRules.name', icon: 'pi pi-sliders-h', tint: 'green' },
      ],
    },
    {
      id: 'points',
      icon: 'pi pi-star',
      pages: [
        { path: '/rewards', label: 'pages.rewards.name', icon: 'pi pi-star', tint: 'yellow', tabLabel: 'nav.pageTabs.rewards' },
        { path: '/reward-playback', label: 'pages.rewardPlayback.name', icon: 'pi pi-play', tint: 'yellow' },
        { path: '/redemptions', label: 'modules.names.redemption', icon: 'pi pi-gift', tint: 'red' },
      ],
    },
    {
      id: 'counters',
      icon: 'pi pi-hashtag',
      pages: [
        { path: '/counters', label: 'modules.names.counter', icon: 'pi pi-hashtag', tint: 'red' },
        { path: '/marathon', label: 'pages.marathon.name', icon: 'pi pi-stopwatch', tint: 'primary' },
      ],
    },
    { id: 'polls', icon: 'pi pi-chart-bar', pages: [{ path: '/polls', label: 'pages.polls.name', icon: 'pi pi-chart-bar', tint: 'blue' }] },
  ]),
  grouped('media', 'pi pi-images', [
    {
      id: 'obs',
      icon: 'pi pi-clone',
      pages: [
        { path: '/scenes', label: 'modules.names.scene', icon: 'pi pi-images', tint: 'blue' },
        { path: '/modes', label: 'pages.modes.name', icon: 'pi pi-sliders-v', tint: 'blue' },
        { path: '/mixer', label: 'pages.mixer.name', icon: 'pi pi-sliders-v', tint: 'blue' },
        { path: '/obs-sources', label: 'pages.obsSources.name', icon: 'pi pi-clone', tint: 'blue' },
      ],
    },
    {
      id: 'music',
      icon: 'pi pi-headphones',
      pages: [
        { path: '/music', label: 'modules.names.bgm', icon: 'pi pi-headphones', tint: 'yellow', tabLabel: 'nav.pageTabs.musicPlayer' },
        { path: '/music-playlists', label: 'pages.musicPlaylists.name', icon: 'pi pi-list', tint: 'yellow' },
        { path: '/music-library', label: 'pages.musicLibrary.name', icon: 'pi pi-folder', tint: 'yellow' },
        { ...soon('/music-requests', 'musicRequests', 'pi pi-youtube'), tint: 'yellow' },
      ],
    },
    { id: 'sound', icon: 'pi pi-volume-up', pages: [{ path: '/sounds', label: 'modules.names.sound', icon: 'pi pi-volume-up', tint: 'primary' }] },
    {
      id: 'widgets',
      icon: 'pi pi-desktop',
      pages: [
        { path: '/screen-tools', label: 'modules.names.screen-tools', icon: 'pi pi-desktop', tint: 'yellow', tabLabel: 'nav.pageTabs.breakCard' },
        { path: '/warnings', label: 'pages.warnings.name', icon: 'pi pi-exclamation-triangle', tint: 'yellow' },
        { ...soon('/goals', 'goals', 'pi pi-flag'), tint: 'yellow' },
        { ...soon('/captions', 'captions', 'pi pi-comment'), tint: 'yellow' },
        { path: '/overlay-look', label: 'pages.overlayLook.name', icon: 'pi pi-palette', tint: 'primary' },
      ],
    },
    {
      id: 'pictures',
      icon: 'pi pi-images',
      pages: [
        { path: '/media', label: 'pages.media.name', icon: 'pi pi-images', tint: 'yellow' },
        { path: '/image-sizes', label: 'pages.imageSizes.name', icon: 'pi pi-image', tint: 'blue' },
      ],
    },
    {
      id: 'avatar',
      icon: 'pi pi-face-smile',
      pages: [
        { path: '/avatar', label: 'pages.avatar.name', icon: 'pi pi-face-smile', tint: 'green', tabLabel: 'nav.pageTabs.avatar3d' },
        { path: '/mic-avatar', label: 'pages.micAvatar.name', icon: 'pi pi-microphone', tint: 'green' },
        { ...soon('/outfits', 'outfits', 'pi pi-user'), tint: 'yellow' },
      ],
    },
  ]),
  grouped('viewers', 'pi pi-users', [
    {
      id: 'viewers',
      icon: 'pi pi-users',
      pages: [
        { path: '/viewers', label: 'pages.viewers.name', icon: 'pi pi-users', tint: 'blue' },
        { path: '/roles', label: 'pages.roles.name', icon: 'pi pi-tags', tint: 'blue' },
      ],
    },
    { id: 'leaderboard', icon: 'pi pi-trophy', pages: [{ path: '/leaderboard', label: 'pages.leaderboard.name', icon: 'pi pi-trophy', tint: 'yellow' }] },
    {
      id: 'raids',
      icon: 'pi pi-send',
      pages: [
        { path: '/shoutouts', label: 'pages.shoutouts.name', icon: 'pi pi-video', tint: 'blue' },
        { path: '/raids', label: 'pages.raids.name', icon: 'pi pi-send', tint: 'blue' },
        { path: '/credits', label: 'pages.credits.name', icon: 'pi pi-list', tint: 'primary' },
      ],
    },
  ]),
]

/** Every page not built yet: grey in the tabs, its URL leads home, and `tile` ones are grey home tiles. */
export const SOON_PAGES = GROUPS.flatMap((g) => g.pages).filter((p) => p.soon)

/**
 * Dev mode (the Vite dev server: `pnpm tauri dev`, `pnpm web:dev`) opens the pages not built yet, to draw them ahead
 * of their backend. Release builds, `cargo run`, unit tests (mode `test`) and E2E (mode `e2e`) keep them grey.
 */
export const showUnbuilt = () => import.meta.env.DEV && import.meta.env.MODE === 'development'

/** Grey and closed: a page not built yet, outside dev mode. */
export const isGrey = (p: TabPage) => !!p.soon && !showUnbuilt()

/** The page tab at a route path, or undefined (settings, not found). */
export const tabPage = (path: string): TabPage | undefined => groupOf(path)?.pages.find((p) => p.path === path)

/** The group a route path belongs to, or undefined (settings, not found). */
export function groupOf(path: string): TabGroup | undefined {
  return GROUPS.find((g) => g.pages.some((p) => p.path === path))
}

/** The category a route path belongs to, or undefined (a group without categories, settings, not found). */
export function categoryOf(path: string): TabCategory | undefined {
  return groupOf(path)?.categories?.find((c) => c.pages.some((p) => p.path === path))
}

/**
 * Where a category goes: the page last seen in it while that page can open, else its first built page that is not
 * turned off; undefined when it has none (the category is grey).
 */
export function categoryTarget(c: TabCategory, hidden: Set<string> = new Set(), last?: string): string | undefined {
  const open = c.pages.filter((p) => !isGrey(p) && !hidden.has(p.path))
  return open.find((p) => p.path === last)?.path ?? open[0]?.path
}

/** A group can be opened while it has a page that is built and not turned off; otherwise its tab is grey. */
export const groupUsable = (g: TabGroup, hidden: Set<string> = new Set()) =>
  g.pages.some((p) => !isGrey(p) && !hidden.has(p.path))

/**
 * Where a group tab goes before any of its pages was visited: its first built page, else its first page; pages in
 * `hidden` (features turned off) are skipped.
 */
export function firstPage(g: TabGroup, hidden: Set<string> = new Set()): string {
  const pages = g.pages.filter((p) => !hidden.has(p.path))
  return (pages.find((p) => !isGrey(p)) ?? pages[0] ?? g.pages[0]).path
}


/** The first `n` items; the one in use (`keep`) takes the last place when it is not among them. */
export function firstKeeping<T>(items: readonly T[], n: number, keep: (item: T) => boolean): readonly T[] {
  if (n >= items.length) return items
  const first = items.slice(0, n)
  const on = items.find(keep)
  if (on && !first.includes(on)) first[n - 1] = on
  return first
}

/**
 * How many tabs fit in `available` pixels, given each tab's width and the gap between items. The last slot holds
 * 「編輯分頁」 (`editWidth`) when every tab fits, else "More" (`moreWidth`) in place of the ones that do not.
 */
export function fittingTabs(widths: number[], gap: number, available: number, moreWidth: number, editWidth: number): number {
  const total = (n: number) => widths.slice(0, n).reduce((sum, w) => sum + w, 0) + gap * Math.max(n - 1, 0)
  if (total(widths.length) + gap + editWidth <= available) return widths.length
  let n = widths.length - 1
  while (n > 0 && total(n) + gap + moreWidth > available) n--
  return n
}

/** Scrolls a sideways tab row (never the page) so its current tab shows, clear of the row's 2rem edge fade. */
export function revealCurrentTab(row: HTMLElement | null | undefined) {
  const tab = row?.querySelector<HTMLElement>('[aria-current]')
  if (!row || !tab) return
  const fade = 32
  const r = row.getBoundingClientRect()
  const c = tab.getBoundingClientRect()
  if (c.left < r.left) row.scrollLeft -= r.left - c.left
  else if (c.right > r.right - fade) row.scrollLeft += Math.min(c.right - (r.right - fade), c.left - r.left)
}
