/*
 * The groups, categories and pages of the admin UI (docs/decisions.md 管理 UI 版面). A desktop window shows them as a path
 * in the app bar (NavCrumb.vue), a phone as a bottom bar of groups and a second row with a group's categories (its pages
 * when it has none). A category's pages, or those of a group without categories, are also a row under the page title.
 * Settings is not among them (it sits behind the gear button), and neither is any route not listed here.
 *
 * Every screen of the design is listed (docs/scope.md 階段 0); a page marked `soon` is not built yet and shows the
 * coming-soon page (`pages.<id>` holds its name and one-line description). `tile` marks the page a coming-soon
 * feature's home tile opens.
 */

import type { RouteLocationNormalizedLoaded } from 'vue-router'

export interface TabPage {
  path: string
  /** i18n key of the page name, also its full page's title. */
  label: string
  /** A built page's icon, beside its full page's title. */
  icon?: string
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
      { path: '/stream-info', label: 'pages.streamInfo.name', icon: 'pi pi-video' },
      { path: '/rehearsal', label: 'pages.rehearsal.name', icon: 'pi pi-play-circle' },
    ],
  },
  {
    id: 'song',
    icon: 'pi pi-microphone',
    pages: [
      { path: '/songs', label: 'pages.songs.name', icon: 'pi pi-microphone' },
      { path: '/song-list', label: 'pages.songList.name', icon: 'pi pi-book' },
      { path: '/song-rules', label: 'pages.songRules.name', icon: 'pi pi-sliders-h' },
      { path: '/singing-booth', label: 'pages.singingBooth.name', icon: 'pi pi-microphone' },
    ],
  },
  grouped('chat', 'pi pi-comments', [
    {
      id: 'chatroom',
      icon: 'pi pi-comments',
      pages: [
        { path: '/chat-log', label: 'pages.chatLog.name', icon: 'pi pi-comments' },
        { path: '/chat', label: 'pages.chatTemplates.name', icon: 'pi pi-palette' },
        { path: '/chat-window', label: 'pages.chatWindow.name', icon: 'pi pi-window-maximize' },
        { path: '/chat-filter', label: 'pages.chatFilter.name', icon: 'pi pi-shield' },
        { path: '/chat-filter-log', label: 'pages.chatFilterLog.name', icon: 'pi pi-history' },
      ],
    },
    {
      id: 'bot',
      icon: 'pi pi-reply',
      pages: [
        { path: '/commands', label: 'pages.commands.name', icon: 'pi pi-reply' },
        { path: '/commands-other', label: 'pages.commandsOther.name', icon: 'pi pi-list' },
        { path: '/timers', label: 'pages.timers.name', icon: 'pi pi-clock' },
        { path: '/greetings', label: 'pages.greetings.name', icon: 'pi pi-heart' },
      ],
    },
  ]),
  grouped('interact', 'pi pi-bolt', [
    {
      id: 'alerts',
      icon: 'pi pi-bell',
      pages: [
        { path: '/alerts', label: 'modules.names.alerts', icon: 'pi pi-bell', tabLabel: 'nav.pageTabs.alertTemplates' },
        { path: '/alert-events', label: 'pages.alertEvents.name', icon: 'pi pi-list' },
        { path: '/alert-log', label: 'pages.alertLog.name', icon: 'pi pi-history' },
      ],
    },
    {
      id: 'checkin',
      icon: 'pi pi-check-square',
      pages: [
        { path: '/checkin', label: 'modules.names.checkin', icon: 'pi pi-check-square', tabLabel: 'nav.pageTabs.checkin' },
        { path: '/card-style', label: 'pages.cardStyle.name', icon: 'pi pi-palette' },
        { path: '/checkin-rules', label: 'pages.checkinRules.name', icon: 'pi pi-sliders-h' },
      ],
    },
    {
      id: 'points',
      icon: 'pi pi-star',
      pages: [
        { path: '/rewards', label: 'pages.rewards.name', icon: 'pi pi-star', tabLabel: 'nav.pageTabs.rewards' },
        { path: '/reward-playback', label: 'pages.rewardPlayback.name', icon: 'pi pi-play' },
        { path: '/redemptions', label: 'modules.names.redemption', icon: 'pi pi-gift' },
      ],
    },
    {
      id: 'counters',
      icon: 'pi pi-hashtag',
      pages: [
        { path: '/counters', label: 'modules.names.counter', icon: 'pi pi-hashtag' },
        { path: '/marathon', label: 'pages.marathon.name', icon: 'pi pi-stopwatch' },
      ],
    },
    { id: 'polls', icon: 'pi pi-chart-bar', pages: [{ path: '/polls', label: 'pages.polls.name', icon: 'pi pi-chart-bar' }] },
  ]),
  grouped('media', 'pi pi-images', [
    {
      id: 'obs',
      icon: 'pi pi-clone',
      pages: [
        { path: '/scenes', label: 'modules.names.scene', icon: 'pi pi-images' },
        { path: '/modes', label: 'pages.modes.name', icon: 'pi pi-sliders-v' },
        { path: '/mixer', label: 'pages.mixer.name', icon: 'pi pi-sliders-v' },
        { path: '/obs-sources', label: 'pages.obsSources.name', icon: 'pi pi-clone' },
      ],
    },
    {
      id: 'music',
      icon: 'pi pi-headphones',
      pages: [
        { path: '/music', label: 'modules.names.bgm', icon: 'pi pi-headphones', tabLabel: 'nav.pageTabs.musicPlayer' },
        { path: '/music-playlists', label: 'pages.musicPlaylists.name', icon: 'pi pi-list' },
        { path: '/music-library', label: 'pages.musicLibrary.name', icon: 'pi pi-folder' },
        { ...soon('/music-requests', 'musicRequests', 'pi pi-youtube') },
      ],
    },
    { id: 'sound', icon: 'pi pi-volume-up', pages: [{ path: '/sounds', label: 'modules.names.sound', icon: 'pi pi-volume-up' }] },
    {
      id: 'widgets',
      icon: 'pi pi-desktop',
      pages: [
        { path: '/screen-tools', label: 'modules.names.screen-tools', icon: 'pi pi-desktop', tabLabel: 'nav.pageTabs.breakCard' },
        { path: '/warnings', label: 'pages.warnings.name', icon: 'pi pi-exclamation-triangle' },
        { ...soon('/goals', 'goals', 'pi pi-flag') },
        { ...soon('/captions', 'captions', 'pi pi-comment') },
        { path: '/overlay-look', label: 'pages.overlayLook.name', icon: 'pi pi-palette' },
      ],
    },
    {
      id: 'pictures',
      icon: 'pi pi-images',
      pages: [
        { path: '/media', label: 'pages.media.name', icon: 'pi pi-images' },
        { path: '/image-sizes', label: 'pages.imageSizes.name', icon: 'pi pi-image' },
      ],
    },
    {
      id: 'avatar',
      icon: 'pi pi-face-smile',
      pages: [
        { path: '/avatar', label: 'pages.avatar.name', icon: 'pi pi-face-smile', tabLabel: 'nav.pageTabs.avatar3d' },
        { path: '/mic-avatar', label: 'pages.micAvatar.name', icon: 'pi pi-microphone' },
        { ...soon('/outfits', 'outfits', 'pi pi-user') },
      ],
    },
  ]),
  grouped('viewers', 'pi pi-users', [
    {
      id: 'viewers',
      icon: 'pi pi-users',
      pages: [
        { path: '/viewers', label: 'pages.viewers.name', icon: 'pi pi-users' },
        { path: '/roles', label: 'pages.roles.name', icon: 'pi pi-tags' },
      ],
    },
    {
      id: 'raids',
      icon: 'pi pi-send',
      pages: [
        { path: '/shoutouts', label: 'pages.shoutouts.name', icon: 'pi pi-video' },
        { path: '/raids', label: 'pages.raids.name', icon: 'pi pi-send' },
        { path: '/credits', label: 'pages.credits.name', icon: 'pi pi-list' },
      ],
    },
    { id: 'leaderboard', icon: 'pi pi-trophy', pages: [{ path: '/leaderboard', label: 'pages.leaderboard.name', icon: 'pi pi-trophy' }] },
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

declare module 'vue-router' {
  interface RouteMeta {
    /** The page the menus mark instead of the route's own path: an editor counts as the page it opens from. */
    navPath?: string
  }
}
/** The path the menus mark for a route. */
export const navPath = (route: Pick<RouteLocationNormalizedLoaded, 'path' | 'meta'>) => route.meta.navPath ?? route.path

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

/** Scrolls a sideways tab row (never the page) so its current tab shows. */
export function revealCurrentTab(row: HTMLElement | null | undefined) {
  const tab = row?.querySelector<HTMLElement>('[aria-current]')
  if (row && tab) revealTab(row, tab)
}

/** On the row's `focusin`: the same for a tab the keyboard reached, since the browser leaves one that shows in part where
    it is. Not for a press, which would move the tab away from the pointer. */
export function revealFocusedTab(e: FocusEvent) {
  const tab = e.target as HTMLElement
  if (tab.matches(':focus-visible')) revealTab(e.currentTarget as HTMLElement, tab)
}

/** Clear of the row's 2rem edge fades. */
function revealTab(row: HTMLElement, tab: HTMLElement) {
  const fade = 32
  const r = row.getBoundingClientRect()
  const c = tab.getBoundingClientRect()
  if (c.left < r.left + fade) row.scrollLeft = Math.max(0, row.scrollLeft - (r.left + fade - c.left))
  else if (c.right > r.right - fade) row.scrollLeft += Math.min(c.right - (r.right - fade), c.left - r.left)
}
