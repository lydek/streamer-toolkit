<template>
  <!-- Sticky on every page (docs/decisions.md 管理 UI 版面); its height is --appbar-h for other sticky parts. -->
  <header ref="bar" class="app-bar" :class="{ scrolled, crumb }" :style="chatRoom ? { [dock.side === 'left' ? 'paddingLeft' : 'paddingRight']: `calc(var(--gutter) + ${chatRoom}px)` } : undefined">
    <div ref="barTop" class="bar-top" :class="{ split }">
      <span ref="brandEl" class="brand">
        <!-- The logo and the name go home; the logo is for the pointer only. -->
        <RouterLink to="/" class="logo" aria-hidden="true" tabindex="-1"><i class="pi pi-video"></i></RouterLink>
        <span class="brand-text">
          <RouterLink to="/" class="brand-name" :title="t('appBar.home')">{{ t('app.name') }}</RouterLink>
          <!-- Which settings profile is in use, with the others behind it; nothing to switch with fewer than two. -->
          <button
            v-if="profiles.list.length > 1"
            ref="profileEl"
            type="button"
            class="profile"
            aria-haspopup="menu"
            aria-controls="profile-menu"
            :aria-expanded="profileOpen"
            @click="profileMenu?.toggle($event)"
          >
            <span v-if="crumb" class="sr-only">{{ t('appBar.profile', { name: '' }) }}</span><span :title="t('appBar.profile', { name: profiles.active })">{{ crumb ? profiles.active : t('appBar.profile', { name: profiles.active }) }}</span><i class="pi pi-angle-down" aria-hidden="true"></i>
          </button>
          <Menu id="profile-menu" ref="profileMenu" :model="profileItems" popup @show="profileOpen = true" @hide="profileOpen = false" />
        </span>
      </span>
      <NavCrumb v-if="crumb" :groups="groups" :hidden="hidden" :group-to="target" :category-to="(c) => categoryTarget(c, hidden, lastInCategory[c.id])" :count-of="countOf" />
      <!-- Screen readers hear going live or ending, never the ticking timer. -->
      <span class="sr-only" aria-live="polite">{{ liveState }}</span>
      <div class="bar-status">
        <!-- 模式, one button each; those that would add a line to the bar wait behind "More". A narrower bar names only
             the one in use; a phone shows icons only. -->
        <div v-if="modes.length && !hidden.has('/modes')" class="modes" role="group" :aria-label="t('pages.modes.name')">
          <button
            v-for="m in shownModes"
            :key="m.id"
            type="button"
            :aria-pressed="activeMode === m.id"
            :aria-label="m.name"
            :title="m.name"
            :disabled="live.obsState?.scene == null"
            :aria-disabled="!!applying || undefined"
            @click="apply(m)"
          >
            <i :class="`pi pi-${m.icon}`" aria-hidden="true"></i><span>{{ m.name }}</span>
          </button>
          <button
            v-if="moreModes.length"
            type="button"
            aria-haspopup="menu"
            aria-controls="modes-more"
            :aria-expanded="modesMoreOpen"
            :aria-label="t('nav.more')"
            :title="t('nav.more')"
            ref="modesMoreEl"
            @click="toggleModesMenu"
          >
            <i class="pi pi-ellipsis-h" aria-hidden="true"></i>
          </button>
          <!-- Never taller than the room under its button: the items scroll inside it, under the search of a long list. -->
          <Menu id="modes-more" ref="modesMenu" class="modes-more" :model="modeItems" :style="{ maxHeight: modesMenuMax }" :pt="modesMenuPt" popup @show="onModesShow" @hide="onModesHide">
            <template v-if="modes.length > 15" #start>
              <InputText
                ref="modesSearchEl"
                :model-value="modesQuery"
                class="modes-search"
                type="search"
                size="small"
                :placeholder="t('nav.searchModes')"
                :aria-label="t('nav.searchModes')"
                autocomplete="off"
                @update:model-value="(v) => (modesQuery = v ?? '')"
                @keydown="onModesSearchKey"
              />
              <p v-if="!modeItems.length" class="modes-none" role="status">{{ t('shownList.none') }}</p>
            </template>
          </Menu>
        </div>
        <!-- One pill. Twitch's view: live since when and for how many viewers, or ended; nothing until Twitch has
             answered. Then what OBS is sending out, which can start before Twitch reports live; nothing while idle. -->
        <button
          v-if="liveState || obsOut"
          type="button"
          class="live-pill"
          :class="{ offline: live.stream?.state !== 'live' }"
          v-bind="lightAttrs"
          @click="openConnections(liveState && !unused.includes('twitch') ? 'twitch' : 'obs', $event.currentTarget)"
        >
          <template v-if="liveState">
            <span class="dot" aria-hidden="true"></span>{{ liveState }}
            <span v-if="liveMeta && metaShown" class="live-meta">{{ liveMeta }}</span>
          </template>
          <span v-if="obsOut" class="obs-out">{{ obsOut }}</span>
        </button>
        <!-- Narrower bars show only the lights that are not connected (prototype); phones show a warning button
             instead, and only while a connection has a problem. -->
        <!-- A service the broadcaster does not use (設定 › 功能) has no light and is never a problem. -->
        <StatusLight
          v-if="!unused.includes('twitch')"
          name="Twitch"
          :light="twitch"
          :class="{ healthy: twitch.state === 'connected' }"
          :title="t(twitch.key)"
          v-bind="lightAttrs"
          @click="openConnections('twitch', $event.currentTarget)"
        />
        <StatusLight
          v-if="!unused.includes('obs')"
          name="OBS"
          :light="obs"
          :class="{ healthy: obs.state === 'connected' }"
          :title="t(obs.key)"
          v-bind="lightAttrs"
          @click="openConnections('obs', $event.currentTarget)"
        />
      </div>
      <div class="bar-tools">
        <Button
          v-if="problems.length"
          class="problem"
          icon="pi pi-exclamation-triangle"
          text
          rounded
          :aria-label="t('nav.problem', { names: formatList(problems.map((p) => p.name)) })"
          v-bind="lightAttrs"
          @click="openConnections(problems[0].section, $event.currentTarget)"
        />
        <Button
          ref="simulateButton"
          class="simulate-open"
          icon="pi pi-wrench"
          :label="t('simulate.dialog.title')"
          text
          :aria-label="t('simulate.dialog.title')"
          :title="t('simulate.dialog.title')"
          @click="simulate?.open()"
        />
        <Button
          v-if="!hidden.has('/chat') && !wide"
          ref="chatButton"
          icon="pi pi-comments"
          text
          rounded
          :aria-label="t('dock.title')"
          aria-controls="chat-dock"
          :aria-expanded="chatOpen"
          @click="toggleChat"
        />
        <Button
          v-if="crumb"
          class="search-open"
          icon="pi pi-search"
          text
          rounded
          :aria-label="t('nav.search')"
          :title="`${t('nav.search')} (Ctrl+K)`"
          aria-haspopup="dialog"
          @click="palette?.open()"
        />
        <Button
          icon="pi pi-cog"
          text
          rounded
          :aria-label="t('settings.title')"
          :aria-current="route.path.startsWith('/settings') ? 'page' : undefined"
          data-page-opener="settings"
          @click="router.push('/settings')"
        />
        <!-- Always last, set apart from chat and settings. -->
        <Button
          class="estop"
          icon="pi pi-stop-circle"
          :label="t('queue.stopLabel')"
          text
          :aria-label="t('queue.stop')"
          :disabled="stopping"
          @click="stop"
        />
      </div>
      <span class="bar-break" aria-hidden="true"></span>
    </div>
    <Teleport v-if="!crumb"  to="#bottom-tabs" defer :disabled="tabBar.position !== 'bottom'">
    <nav ref="tabsEl" class="tabs" :class="{ bottom: tabBar.position === 'bottom' }" :aria-label="t('nav.label')">
      <template v-for="(g, i) in pinned" :key="g.id">
        <a
          v-if="groupUsable(g, hidden)"
          :href="router.resolve(target(g)).href"
          :hidden="i >= shown"
          :aria-current="groupCurrent(g)"
          data-group-tab
          @click.prevent="router.push(target(g))"
        >
          <i :class="g.icon" aria-hidden="true"></i>{{ t(`nav.groups.${g.id}`)
          }}<PendingCount :n="countOf(g.pages.map((p) => p.path))" />
        </a>
        <!-- No built page to open (none built yet, or every built one turned off): grey, not focusable. -->
        <span v-else class="off" :hidden="i >= shown" aria-disabled="true" :title="t('home.unbuilt')" data-group-tab>
          <i :class="g.icon" aria-hidden="true"></i>{{ t(`nav.groups.${g.id}`) }}
          <span class="sr-only">{{ t('home.unbuilt') }}</span>
        </span>
      </template>
      <button
        ref="moreEl"
        type="button"
        class="more"
        :class="{ current: currentInMore }"
        :hidden="!measuring && !needMore"
        aria-haspopup="true"
        aria-controls="tabs-more"
        :aria-expanded="moreOpen"
        @click="moreMenu?.toggle($event)"
      >
        <i class="pi pi-ellipsis-h" aria-hidden="true"></i>{{ t('nav.more') }}
      </button>
      <!-- With nothing in "More", 「調整分頁」 sits in the bar itself, set off from the tabs by a rule; otherwise it is the
           last item of "More". Sliders, not a pencil, so it does not read as editing the page. -->
      <button ref="editEl" :hidden="!measuring && needMore" type="button" class="more edit" @click="editor?.open()">
        <i class="pi pi-sliders-h" aria-hidden="true"></i>{{ t('nav.editDirect') }}
      </button>
      <Menu id="tabs-more" ref="moreMenu" class="tabs-more" :model="moreItems" :pt="morePt" popup @show="moreOpen = true" @hide="onMoreHide" />
    </nav>
    </Teleport>
    <TabBarEditor ref="editor" :groups="groups.map((g) => g.id)" />
    <CommandPalette ref="palette" :hidden="hidden" />
    <SimulateDialog ref="simulate" :bgm="live.bgm" :overlays="live.overlays" @closed="simulateButton?.$el.focus()" />
    <!-- Second row: the group's categories, or its pages when it has none. With the tabs at the bottom it goes
         there too, right above them. -->
    <Teleport v-if="!crumb"  to="#bottom-tabs" defer :disabled="tabBar.position !== 'bottom'">
    <nav
      v-if="subItems.length > 1"
      ref="subTabsEl"
      class="sub-tabs"
      :class="{ 'at-start': subSide.atStart.value, 'at-end': subSide.atEnd.value, bottom: tabBar.position === 'bottom' }"
      :aria-label="t('nav.sub')"
      v-on="subSide.on"
      @click.capture="subSide.click"
    >
      <template v-for="item in subItems" :key="item.key">
        <span v-if="!item.to" class="off" aria-disabled="true" :title="t('home.unbuilt')">
          <i v-if="item.icon" :class="item.icon" aria-hidden="true"></i>{{ item.label }}<span class="sr-only">{{ t('home.unbuilt') }}</span>
        </span>
        <RouterLink v-else v-slot="{ href, navigate }" :to="item.to" custom>
          <a :href="href" :aria-current="item.current" @click="navOpened.path = item.to!; navigate($event)"
            ><i v-if="item.icon" :class="item.icon" aria-hidden="true"></i><span class="tab-label" :data-label="item.label">{{ item.label }}</span><PendingCount :n="item.pending"
          /></a>
        </RouterLink>
      </template>
    </nav>
    </Teleport>
  </header>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Menu from 'openvue/menu'
import type { MenuItem } from 'openvue/menuitem'
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { useToast } from 'openvue/usetoast'
import { errorMessage } from '../../../src/i18n'
import { ApiError, api, client } from '../../../src/admin/api'
import { useAppEventsState } from '../../../src/admin/appEvents'
import { drawerId, useDrawer } from '../../../src/admin/drawer'
import { clockText } from '../../../src/clock'
import { TOAST_MS, errorToast, successToast, warnToast } from '../../../src/admin/toasts'
import { modes as stageModes } from './modes'
import { profiles, useProfile } from './profiles'
import { waitingMasked } from './masked'
import PendingCount from '../../../src/admin/PendingCount.vue'
import StatusLight from '../../../src/admin/StatusLight.vue'
import { DOCK_WIDE_QUERY, saveDock, setChatToggle, setOpen, setSheet, shownWidth, useDock } from './dock'
import { useModules } from '../../../src/admin/features'
import { useTabBar } from '../../../src/admin/tabbar'
import TabBarEditor from '../../../src/admin/TabBarEditor.vue'
import NavCrumb from './NavCrumb.vue'
import CommandPalette from './CommandPalette.vue'
import SimulateDialog from '../../../src/admin/SimulateDialog.vue'
import { navOpened } from '../../../src/admin/page'
import { useApplyMode, useModes } from '../../../src/admin/useModes'
import { useSideScroll } from './sideScroll'
import { GROUPS, type TabGroup, categoryOf, categoryTarget, firstPage, fittingTabs, groupOf, groupUsable, isGrey, firstKeeping, revealCurrentTab } from '../../../src/admin/tabs'
import { formatList } from '../../../src/format'

const { t } = useI18n()
const route = useRoute()
const router = useRouter()
const drawer = useDrawer()
const toast = useToast()

// Started by the app (appEvents.ts), which also feeds the alert list the chat panel shows and the tabs' waiting counts.
const { live, pending, twitch, obs, unused } = useAppEventsState()
// Not the waiting redemptions while home masks how many there are.
const countOf = (paths: string[]) => pending.countOf(waitingMasked.value ? paths.filter((p) => p !== '/redemptions') : paths)
const { modes, active: activeMode } = useModes()
const { applying, apply } = useApplyMode()

// A wide bar stays one line while giving way can make it: as many mode buttons as fit, then without the stream's time
// and viewers. Otherwise (and on a narrow bar) as many as add no line to it. The one in use always keeps its button.
const barTop = ref<HTMLElement>()
const brandEl = ref<HTMLElement>()
const modesShown = ref(Infinity)
const metaShown = ref(true)
// A wide bar that is two lines anyway takes the narrow layout: the tools beside the name, the status under them.
const split = ref(false)
// Whether the other modes show their names (the container query on .modes below).
const namesShown = ref(true)
// Without names a mode is its icon, so one whose icon another mode has too waits behind "More": a row of the same moon
// says nothing.
const tellable = computed(() =>
  namesShown.value
    ? modes.value
    : modes.value.filter((m) => m.id === activeMode.value || modes.value.every((x) => x.id === m.id || x.icon !== m.icon)),
)
const shownModes = computed(() => firstKeeping(tellable.value, modesShown.value, (m) => m.id === activeMode.value))
const moreModes = computed(() => modes.value.filter((m) => !shownModes.value.includes(m)))
const modesMenu = ref<InstanceType<typeof Menu>>()
const modesMoreOpen = ref(false)
const modesQuery = ref('')
const modesMoreEl = ref<HTMLElement>()
const modesSearchEl = ref<{ $el: HTMLElement }>()
const modesMenuMax = ref('')
const modesList = () => document.getElementById('modes-more_list')
function toggleModesMenu(event: MouseEvent) {
  if (!modesMoreOpen.value) {
    modesQuery.value = ''
    // From under the button to the window's edge; a button too low for that leaves the whole window.
    const below = innerHeight - (event.currentTarget as HTMLElement).getBoundingClientRect().bottom - 8
    modesMenuMax.value = `${Math.floor(below >= 160 ? below : innerHeight - 16)}px`
  }
  modesMenu.value?.toggle(event)
}
function onModesShow() {
  modesMoreOpen.value = true
  modesSearchEl.value?.$el.focus({ preventScroll: true })
}
// Esc from anywhere in the menu removes what had the focus; an outside click on another control keeps its own.
async function onModesHide() {
  modesMoreOpen.value = false
  modesFocus = true
  if (modesStale) await fitModes()
  else await focusModesMore()
}
// Measuring draws "More" anew, so the focus it has, or is owed, goes back to it after the last run.
let modesFocus = false
async function focusModesMore() {
  await nextTick()
  if (!modesFocus || modesMoreOpen.value) return
  modesFocus = false
  const at = document.activeElement
  if (!at || at === document.body || document.getElementById('modes-more')?.contains(at)) modesMoreEl.value?.focus()
}
function onModesSearchKey(event: KeyboardEvent) {
  if (event.isComposing) return
  if (event.key === 'Escape') modesMenu.value?.hide()
  else if (event.key === 'ArrowDown') {
    event.preventDefault()
    modesList()?.focus()
  }
}
// The arrow keys move a highlight, not the focus, so the list does not scroll to it by itself.
const revealMode = () => void requestAnimationFrame(() => modesList()?.querySelector('.p-focus')?.scrollIntoView({ block: 'nearest' }))
const modesMenuPt = { list: { onKeydown: revealMode } }
const modeItems = computed<MenuItem[]>(() =>
  moreModes.value
    .filter((m) => m.name.toLowerCase().includes(modesQuery.value.trim().toLowerCase()))
    .map((m) => ({
      label: m.name,
      icon: `pi pi-${m.icon}`,
      disabled: live.value.obsState?.scene == null || !!applying.value,
      command: () => void apply(m),
    })),
)
let modesRun = 0
const chatRoom = ref(0)
let modesStale = false
async function fitModes() {
  const row = barTop.value
  if (!row) return
  // Measuring takes the buttons and the menu's items away for a moment, which would scroll an open menu to the top.
  modesStale = modesMoreOpen.value
  if (modesStale) return
  const run = ++modesRun
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize)
  // The chat log shows neither the docked chat panel nor its closed tab (ChatDock.vue): the bar leaves free the room
  // they take on the other pages (the tab's 2.25rem, App.vue). It then has the same width, for its container queries
  // too, and so the same lines, buttons and place of the page tabs, from one page to the next.
  chatRoom.value = route.path === '/chat-log' && dock.loaded && wide.value && !hidden.value.has('/chat') ? (dock.open ? shownWidth(dock.width, innerWidth) : 2.25 * rem) : 0
  await nextTick()
  if (run !== modesRun) return
  namesShown.value = row.clientWidth > 70 * rem
  if (modesMoreEl.value && document.activeElement === modesMoreEl.value) modesFocus = true
  await measureModes(row, run)
  if (run === modesRun) await focusModesMore()
}
async function measureModes(row: HTMLElement, run: number) {
  // Nothing paints between the tries: each await is a microtask.
  const show = async (n: number) => {
    modesShown.value = n
    await nextTick()
  }
  // The most buttons for which fits() holds, -1 for not even one. All of them first: without "More" they can fit where
  // one fewer with it does not.
  const most = async (fits: () => boolean) => {
    await show(modes.value.length)
    if (fits()) return modes.value.length
    let low = 0
    let high = modes.value.length - 1
    while (low < high && run === modesRun) {
      const mid = (low + high + 1) >> 1
      await show(mid)
      if (fits()) low = mid
      else high = mid - 1
    }
    return low || -1
  }
  split.value = false
  metaShown.value = true
  if (!isPhone.value && row.clientWidth > 832) {
    // One line: the tools, last in the row, still start beside the name.
    const tools = row.querySelector('.bar-tools')
    const oneLine = () =>
      row.scrollWidth <= row.clientWidth && (!tools || tools.getBoundingClientRect().top < brandEl.value!.getBoundingClientRect().bottom)
    for (const meta of [true, false]) {
      metaShown.value = meta
      const n = await most(oneLine)
      if (run !== modesRun) return
      if (n >= 0) return void (modesShown.value = n)
    }
    metaShown.value = true
    split.value = true
  }
  const height = () => (row.scrollWidth > row.clientWidth ? Infinity : row.offsetHeight)
  await show(1)
  const base = height()
  // Not even one fits (large text in a narrow window): the rest stay in "More".
  if (run !== modesRun || base === Infinity) return
  const n = await most(() => height() <= base)
  if (run === modesRun) modesShown.value = n
}

// How long the stream has run, ticking each second, and the viewers from the last minute's check.
const now = ref(Date.now())
const clock = window.setInterval(() => (now.value = Date.now()), 1000)
const liveState = computed(() => {
  const state = live.value.stream?.state
  return state === 'live' ? t('nav.live') : state === 'offline' ? t('nav.offline') : ''
})
const liveMeta = computed(() => {
  const s = live.value.stream
  if (s?.state !== 'live' || !s.startedAt) return ''
  const hms = clockText(now.value - Date.parse(s.startedAt))
  return s.viewers === undefined ? hms : `${hms} · ${t('nav.viewers', { n: s.viewers })}`
})
const obsOut = computed(() =>
  [live.value.obsState?.streaming && t('nav.streaming'), live.value.obsState?.recording && t('nav.recording')]
    .filter(Boolean)
    .join('·'),
)
const problems = computed(() =>
  [
    { name: 'Twitch', section: 'twitch' as const, light: twitch.value },
    { name: 'OBS', section: 'obs' as const, light: obs.value },
  ].filter((c) => !unused.value.includes(c.section) && (c.light.state === 'error' || c.light.state === 'reconnecting')),
)

// On home the lights open the connections drawer; elsewhere they go to that section of settings.
const lightAttrs = computed(() =>
  route.path === '/'
    ? { 'aria-expanded': drawer.current.value === 'connections', 'aria-controls': drawerId('connections') }
    : {},
)
function openConnections(section: 'twitch' | 'obs', el: EventTarget | null) {
  if (route.path !== '/') void router.push({ path: '/settings/connections', hash: `#${section}` })
  else if (drawer.current.value === 'connections') void drawer.close()
  else void drawer.open('connections', el)
}

// A group tab goes back to the page last seen in that group, and a category to the one last seen in it.
const lastPage = reactive<Record<string, string>>({})
const lastInCategory = reactive<Record<string, string>>({})
const group = computed(() => groupOf(route.path))
watch(
  () => route.path,
  (path) => {
    const g = groupOf(path)
    if (g) lastPage[g.id] = path
    const c = categoryOf(path)
    if (c) lastInCategory[c.id] = path
  },
  { immediate: true },
)
// Pages of features turned off in settings are hidden, and so is a group left with none.
const { hidden } = useModules()

// The prototype's other screens (首頁, 開播前檢查) still read the old store: keep its mode in step.
watch(activeMode, (id) => {
  const mode = modes.value.find((m) => m.id === id)
  if (mode) stageModes.active = mode.name
})

const profileEl = ref<HTMLElement>()
const profileMenu = ref<InstanceType<typeof Menu>>()
const profileOpen = ref(false)
// The one in use carries a check; the others keep its room so the names line up.
const profileItems = computed<MenuItem[]>(() => [
  ...profiles.list.map((p) => ({
    label: p.name,
    icon: p.name === profiles.active ? 'pi pi-check' : 'pi pi-fw',
    command: () => void pickProfile(p.name),
  })),
  { separator: true },
  { label: t('appBar.manageProfiles'), icon: 'pi pi-cog', command: () => void router.push('/settings/profiles') },
])
async function pickProfile(name: string) {
  const text = useProfile(name)
  profileEl.value?.focus()
  if (!text) return
  await nextTick()
  // Home and 設定 › 設定檔 show the note with 復原; anywhere it is not on screen, a toast says it.
  const onScreen = [...document.querySelectorAll('.pf-done')].some((b) => {
    const r = b.getBoundingClientRect()
    return r.height > 0 && r.bottom > 60 && r.top < innerHeight
  })
  if (!onScreen) toast.add(successToast(text))
}

// Emergency stop: ends what plays and cancels what waits on the presentation queue; records are not touched.
const stopping = ref(false)
async function stop() {
  stopping.value = true
  try {
    const { stopped, cancelled } = await api(client.POST('/api/admin/queue/stop'))
    toast.add({ ...warnToast(t('queue.stopped', { stopped: Number(stopped), cancelled })), life: TOAST_MS.medium })
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  } finally {
    stopping.value = false
  }
}

// The chat button: docks or undocks the panel on wide windows (saved), slides it in on narrower ones.
const dock = useDock()
const wideQuery = window.matchMedia(DOCK_WIDE_QUERY)
const wide = ref(wideQuery.matches)
const onWide = () => (wide.value = wideQuery.matches)
wideQuery.addEventListener('change', onWide)
const chatOpen = computed(() => (wide.value ? dock.open : dock.sheet))
function toggleChat() {
  if (!wide.value) {
    setSheet(!dock.sheet)
    return
  }
  setOpen(!dock.open)
  saveDock().catch((e) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e))))
}
const simulate = ref<InstanceType<typeof SimulateDialog>>()
const simulateButton = ref<{ $el: HTMLElement }>()
const chatButton = useTemplateRef<{ $el: HTMLElement }>('chatButton')
watch(chatButton, (b) => setChatToggle(b?.$el), { flush: 'post' })
onBeforeUnmount(() => setChatToggle(undefined))
const groups = computed(() => GROUPS.filter((g) => g.pages.some((p) => !hidden.value.has(p.path))))
// The user's tab bar: pinned groups in their order are in the bar; the others are always in "More".
const tabBar = useTabBar()
const editor = ref<InstanceType<typeof TabBarEditor>>()
const pinned = computed(() =>
  tabBar.groups === null ? groups.value : tabBar.groups.flatMap((id) => groups.value.find((g) => g.id === id) ?? []),
)
const unpinned = computed(() => groups.value.filter((g) => !pinned.value.includes(g)))
// The second row: categories with a page left (grey when none of them is built), or a group's own pages. A
// category is the current one while one of its pages is open; it is the page itself when that is its only page.
const subItems = computed<{ key: string; label: string; icon?: string; pending: number; to?: string; current?: 'page' | 'true'}[]>(() => {
  const g = group.value
  if (!g) return []
  if (!g.categories)
    return g.pages
      .filter((p) => !hidden.value.has(p.path))
      .map((p) => ({
        key: p.path,
        label: t(p.label),
        // Home has no full page (so no icon of its own): its group's icon stands in.
        icon: p.icon ?? p.soon?.icon ?? g.icon,
        pending: countOf([p.path]),
        to: isGrey(p) ? undefined : p.path,
        current: p.path === route.path ? 'page' : undefined,
      }))
  return g.categories.flatMap((c) => {
    const pages = c.pages.filter((p) => !hidden.value.has(p.path))
    if (!pages.length) return []
    const open = pages.some((p) => p.path === route.path)
    return [{
      key: c.id,
      label: t(`nav.categories.${c.id}`),
      icon: c.icon,
      pending: countOf(pages.map((p) => p.path)),
      to: categoryTarget(c, hidden.value, lastInCategory[c.id]),
      current: open ? (pages.length === 1 ? ('page' as const) : ('true' as const)) : undefined,
    }]
  })
})
const target = (g: TabGroup) => {
  const last = lastPage[g.id]
  return last && !hidden.value.has(last) ? last : firstPage(g, hidden.value)
}
// A one-page group is the page itself; a group with sub-tabs is only the current group, its sub-tab is the page.
const groupCurrent = (g: TabGroup) => (g !== group.value ? undefined : g.pages.length === 1 ? 'page' : 'true')

// Tabs that do not fit go into "More"; with room for all of them there is no "More".
const tabsEl = ref<HTMLElement>()
const moreEl = ref<HTMLElement>()
const editEl = ref<HTMLElement>()
const moreMenu = ref<InstanceType<typeof Menu>>()
const moreOpen = ref(false)
// Picking an item removes the menu, which drops focus; it goes back to "More" unless the item moved it (the tab
// editor dialog).
function onMoreHide() {
  moreOpen.value = false
  void nextTick(() => {
    if (!document.activeElement || document.activeElement === document.body) moreEl.value?.focus()
  })
}
const shown = ref(GROUPS.length)
const measuring = ref(false)
const inMore = computed(() => [...pinned.value.slice(shown.value), ...unpinned.value])
const needMore = computed(() => inMore.value.length > 0)
const currentInMore = computed(() => !!group.value && inMore.value.includes(group.value))
const moreItems = computed<MenuItem[]>(() => [
  ...inMore.value.map((g) => ({
    label: t(`nav.groups.${g.id}`),
    icon: g.icon,
    class: g === group.value ? 'current' : undefined,
    disabled: !groupUsable(g, hidden.value),
    command: () => void router.push(target(g)),
  })),
  { separator: true },
  { label: t('nav.edit'), icon: 'pi pi-sliders-h', class: 'edit', command: () => editor.value?.open() },
])

// Grey items also say why when hovered, like the grey tabs.
const morePt = {
  item: ({ context }: { context: { disabled: boolean } }) => (context.disabled ? { title: t('home.unbuilt') } : {}),
}

// Below 600px the tabs are a bottom bar with room for the first PHONE_TABS groups; the rest go into "More".
const PHONE_TABS = 4
const phone = window.matchMedia('(max-width: 599.98px)')
// A desktop window has the path in the bar (NavCrumb); a phone keeps the bottom bar.
const isPhone = ref(phone.matches)
const onPhone = () => (isPhone.value = phone.matches)
phone.addEventListener('change', onPhone)
const crumb = computed(() => !isPhone.value)
const palette = ref<InstanceType<typeof CommandPalette>>()
// Ctrl+K opens the page search from anywhere, a text field too.
const onSearchKey = (e: KeyboardEvent) => {
  if (!e.isComposing && (e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'k') {
    e.preventDefault()
    palette.value?.toggle()
  }
}
window.addEventListener('keydown', onSearchKey)

async function fit() {
  measuring.value = true
  shown.value = pinned.value.length
  await nextTick()
  const nav = tabsEl.value
  if (phone.matches) shown.value = Math.min(pinned.value.length, PHONE_TABS)
  else if (nav && moreEl.value && editEl.value) {
    const tabs = [...nav.querySelectorAll<HTMLElement>('[data-group-tab]')]
    const style = getComputedStyle(nav)
    // Exact widths: offsetWidth rounds, and the rounding adds up over six tabs.
    const width = (el: HTMLElement) => el.getBoundingClientRect().width
    shown.value = fittingTabs(
      tabs.map(width),
      parseFloat(style.columnGap) || 0,
      nav.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight),
      width(moreEl.value),
      width(editEl.value),
    )
  }
  measuring.value = false
}

// Sub-tabs scroll sideways in one row (a mouse drags it); a fade at either edge says there is more that way.
const subTabsEl = ref<HTMLElement>()
const subSide = useSideScroll(subTabsEl)
const checkSubEnd = subSide.check
watch(group, () => void nextTick(checkSubEnd), { flush: 'post' })
// The current sub-tab may sit past the row's right edge on a narrow window: scroll the row (not the page) to it.
const revealSubTab = () => {
  revealCurrentTab(subTabsEl.value)
  checkSubEnd()
}
watch(() => route.path, () => void nextTick(revealSubTab), { flush: 'post' })
// A count appearing widens its tab, so the tabs that fit are measured again; a window narrowed to a phone gets its
// bottom bar only then.
watch([pinned, () => tabBar.position, pending.counts, waitingMasked, isPhone], () => void fit())

const bar = ref<HTMLElement>()
const scrolled = ref(false)
// The whole bar stays: both ways have the nav in the bar itself, and a phone's tabs are the bottom bar.
let barHeight = ''
function setBarHeight() {
  // The bar's height, for the parts that stick under it.
  const height = `${bar.value?.offsetHeight ?? 0}px`
  // Written only when it changes: a write on every scroll event would lay the page out again before the next read.
  if (height === barHeight) return
  barHeight = height
  document.documentElement.style.setProperty('--appbar-h', height)
}
function onScroll() {
  scrolled.value = window.scrollY > 0
  setBarHeight()
}
let barObserver: ResizeObserver | undefined
let tabsObserver: ResizeObserver | undefined
let modesObserver: ResizeObserver | undefined
// Whatever changes the room beside the buttons: the pill, a light, a connection problem, the name in use, the path and
// its counts, the profile's name, the chat panel (measured on the chat log, which hides it).
watch(
  [modes, activeMode, hidden, liveState, () => liveMeta.value.length, obsOut, problems, twitch, obs, unused, () => route.path, pending.counts, waitingMasked, () => profiles.active, () => dock.loaded, () => dock.open, () => dock.width],
  () => void fitModes(),
  { flush: 'post' },
)

onMounted(() => {
  window.addEventListener('scroll', onScroll, { passive: true })
  onScroll()
  // The bar at the bottom (App.vue) too: --bottom-tabs-h, 0 while the tabs are at the top.
  const bottomTabs = document.getElementById('bottom-tabs')
  barObserver = new ResizeObserver(() => {
    onScroll()
    document.documentElement.style.setProperty('--bottom-tabs-h', `${bottomTabs?.offsetHeight ?? 0}px`)
  })
  if (bar.value) barObserver.observe(bar.value)
  if (bottomTabs) barObserver.observe(bottomTabs)
  tabsObserver = new ResizeObserver(() => {
    moreMenu.value?.hide()
    void fit()
    revealSubTab()
  })
  // A window widened or narrowed past the phone width gets a new row (or its first one), watched from then on.
  watch(
    tabsEl,
    (nav) => {
      tabsObserver?.disconnect()
      if (nav) tabsObserver?.observe(nav)
    },
    { immediate: true, flush: 'post' },
  )
  // The row's width, and the name's size for a new text size; the row's height follows the fit itself.
  let size = ''
  modesObserver = new ResizeObserver(() => {
    const next = `${barTop.value?.clientWidth} ${brandEl.value?.offsetHeight} ${getComputedStyle(document.documentElement).fontSize}`
    if (next === size) return
    size = next
    modesMenu.value?.hide()
    void fitModes()
  })
  if (barTop.value) modesObserver.observe(barTop.value)
  if (brandEl.value) modesObserver.observe(brandEl.value)
  void nextTick(revealSubTab)
})
onBeforeUnmount(() => {
  window.clearInterval(clock)
  window.removeEventListener('scroll', onScroll)
  window.removeEventListener('keydown', onSearchKey)
  phone.removeEventListener('change', onPhone)
  wideQuery.removeEventListener('change', onWide)
  barObserver?.disconnect()
  tabsObserver?.disconnect()
  modesObserver?.disconnect()
  document.documentElement.style.removeProperty('--appbar-h')
  document.documentElement.style.removeProperty('--bottom-tabs-h')
})
</script>

<style scoped>
.app-bar {
  /* The bar's own width picks what it shows, so anything that narrows it (a docked panel later) works the same. */
  container: top / inline-size;
  position: sticky;
  top: 0;
  z-index: 5;
  padding: 0.75rem var(--gutter) 0;
  background: var(--p-surface-950);
}

/* No rule under the bar, only a hairline once the page scrolls under it (prototype). */
.app-bar.scrolled {
  box-shadow:
    0 1px 0 var(--p-surface-800),
    0 0.5rem 1rem -0.5rem rgb(0 0 0 / calc(0.5 * var(--tk-shadow-scale, 1)));
}

/* The path holds the nav, so the bar is one thin row: no tabs under it, a hairline in place of their rule. */
.app-bar.crumb {
  padding-block: 0.5rem;
  border-bottom: 1px solid var(--p-surface-800);
}

/* The tools shrink to icons where the bar is one thin row, so the row still holds the modes and the status. */
.app-bar.crumb .simulate-open :deep(.p-button-label) {
  display: none;
}

/* The path names where you are; the profile switcher stays. */
.app-bar.crumb .brand-name {
  display: none;
}

.app-bar.crumb .brand {
  margin-right: 0;
}

/* A phone keeps the icon alone. */
@container top (max-width: 37.5rem) {
  .estop :deep(.p-button-label) {
    display: none;
  }
}

.bar-top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
}

.modes {
  display: inline-flex;
  padding: 0.1875rem;
  border-radius: 999px;
  background: var(--p-surface-900);
}

.modes button {
  display: flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.3125rem 0.75rem;
  border: 0;
  border-radius: 999px;
  background: none;
  color: var(--p-surface-300);
  font: inherit;
  font-size: 0.875rem;
  white-space: nowrap;
  cursor: pointer;
}

/* A long name never pushes the bar wider. */
.modes button > span {
  max-width: 8rem;
  overflow: hidden;
  text-overflow: ellipsis;
}

.modes button[aria-pressed='true'] {
  background: var(--p-surface-700);
  color: var(--p-text-color);
}

.modes button:disabled,
.modes button[aria-disabled='true'] {
  opacity: 0.5;
  cursor: not-allowed;
}

@container top (max-width: 70rem) {
  .modes button[aria-pressed='false'] > span {
    display: none;
  }
}

@media (max-width: 599.98px) {
  .modes button > span {
    display: none;
  }

  /* Narrow enough that the warning and simulate stay on this line: square icon buttons, the group as tall as the
     live pill beside it (40px buttons, a touch target the group's 2px edge rounds up to 44px). */
  .modes {
    padding: 0.125rem;
  }

  .modes button {
    justify-content: center;
    width: 2.5rem;
    height: 2.5rem;
    min-height: 0;
    padding: 0;
  }
}

.brand {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  margin-right: auto;
  font-size: 1.125rem;
  font-weight: 600;
}

/* The prototype's solid primary square: dark icon on the primary colour (contrast well over 3:1 both ways). */
.brand a.logo {
  color: var(--p-primary-contrast-color);
  /* Keeps its size on a touch screen. */
  min-height: 0;
}

.logo {
  display: grid;
  flex: none;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 6px;
  background: var(--p-primary-color);
  color: var(--p-primary-contrast-color);
  font-size: 1.125rem;
}

.brand-text {
  display: grid;
  justify-items: start;
  min-width: 0;
}

/* A touch screen makes the link taller than its text. */
.brand-name {
  display: flex;
  align-items: center;
}

.profile {
  display: inline-flex;
  min-block-size: 1.5rem;
  align-items: center;
  gap: 0.25rem;
  padding: 0 0.5rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 999px;
  background: var(--p-surface-900);
  color: var(--p-surface-300);
  font: inherit;
  font-size: 0.8125rem;
  font-weight: 400;
  white-space: nowrap;
  cursor: pointer;
}

/* A long name gives way (the button's title holds it whole). */
.profile > span:not(.sr-only) {
  min-width: 0;
  max-width: 12rem;
  overflow: hidden;
  text-overflow: ellipsis;
}

.profile:hover {
  border-color: var(--p-primary-color);
}

/* A phone has no room for it; 首頁's 今天播 and 設定 › 設定檔 switch there. */
@media (max-width: 599.98px) {
  .profile {
    display: none;
  }
}

.brand a {
  color: inherit;
  text-decoration: none;
}

/* Wide: name, status and tools on one row. Each group wraps as one unit, so settings never ends up alone on a line;
   only a group wider than the bar itself (very large text) wraps inside. */
.bar-status,
.bar-tools {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  min-width: 0;
  align-items: center;
  gap: 0.5rem;
}

.bar-status:empty {
  display: none;
}

.bar-break {
  display: none;
}

/* Narrow (the prototype's rule): the tools stay beside the name, the status takes the second row. In px, not rem: a
   large text size must not force the second row on a bar where everything still fits. */
@container top (max-width: 832px) {
  .bar-tools {
    order: 1;
  }

  .bar-status {
    order: 2;
    flex-basis: 100%;
    justify-content: flex-start;
  }
}

/* A wide bar that cannot be one line (fitModes) does the same. */
.split > .bar-tools {
  order: 1;
}

.split > .bar-status {
  order: 2;
  flex-basis: 100%;
  justify-content: flex-start;
}

.estop {
  position: relative;
  /* OpenVue clips its buttons; the divider sits outside. */
  overflow: visible;
  margin-left: 0.5rem;
  color: var(--p-red-400, #f87171);
}

/* The divider sits halfway between settings and the stop. */
.estop::before {
  content: '';
  position: absolute;
  top: 20%;
  left: -0.5rem;
  width: 1px;
  height: 60%;
  background: var(--p-surface-600);
}

.live-pill {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.125rem 0.625rem;
  border: 0;
  border-radius: 999px;
  background: color-mix(in srgb, var(--p-red-400) 14%, var(--p-surface-900));
  color: inherit;
  font: inherit;
  font-size: 0.875rem;
  white-space: nowrap;
  cursor: pointer;
}

.live-pill:hover {
  background: color-mix(in srgb, var(--p-red-400) 24%, var(--p-surface-900));
}

.live-pill .dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  position: relative;
  background: var(--p-red-500, #ef4444);
}

/* The pulse is a pseudo-element scaled and faded: compositor only, so hours of live time cost no repaints. */
.live-pill .dot::after {
  content: '';
  position: absolute;
  inset: 0;
  border-radius: inherit;
  background: inherit;
  animation: live 1.8s ease-out infinite;
}

@keyframes live {
  0% {
    opacity: 0.6;
    transform: scale(1);
  }

  70%,
  100% {
    opacity: 0;
    transform: scale(2.6);
  }
}

@media (prefers-reduced-motion: reduce) {
  .live-pill .dot::after {
    animation: none;
  }
}

.live-meta {
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
}

.live-pill.offline {
  background: var(--p-surface-900);
  color: var(--p-text-muted-color);
}

.live-pill.offline:hover {
  background: var(--p-surface-800);
}

.live-pill.offline .dot {
  background: var(--p-surface-500);
}

.live-pill.offline .dot::after {
  animation: none;
}

/* Narrower bars (chat docked at 1366px and 1280px, phones) keep only 「直播中」. 1366px with chat docked leaves a
   62.1rem bar, which the meta does not fit beside two status lights. */
@container top (max-width: 63rem) {
  .live-meta {
    display: none;
  }
}

/* OBS's output after Twitch's state, behind a thin rule; on its own while Twitch has not answered. */
.obs-out {
  color: var(--p-red-400, #f87171);
  font-size: 0.8125rem;
  font-weight: 600;
}

.obs-out:not(:first-child) {
  padding-left: 0.5rem;
  border-left: 1px solid var(--p-surface-600);
}

.problem {
  display: none;
}

.problem {
  color: var(--p-yellow-400);
}

/* Everything shown needs about 84rem of bar, so the connected lights go first (prototype). */
@container top (max-width: 84rem) {
  .healthy {
    display: none;
  }
}

@container top (max-width: 70rem) {
  /* A connected light keeps its dot and name; one that is not keeps its state text too (colour alone is not a cue), so the tools stay on the first row. */
  .bar-status > .light.connected :deep(.light-text) {
    display: none;
  }

  /* A narrower bar shows only the icon; the button keeps its name. */
  .simulate-open :deep(.p-button-label) {
    display: none;
  }
}

.tabs {
  display: flex;
  gap: 0.25rem;
  margin-top: 0.5rem;
  /* The rule is under the group tabs; the category row below has none (prototype). */
  border-bottom: 1px solid var(--p-surface-800);
  /* Until a resize has been measured, tabs that no longer fit must not widen the page; the margin keeps focus rings. */
  overflow: clip;
  overflow-clip-margin: 0.25rem;
}

.tabs > a,
.tabs > .off,
.tabs > .more {
  flex: none;
  display: inline-flex;
  align-items: center;
  gap: 0.625rem;
  padding: 0.625rem 0.875rem;
  border: 0;
  border-bottom: 2px solid transparent;
  background: none;
  color: var(--p-text-muted-color);
  font: inherit;
  font-size: 0.9375rem;
  white-space: nowrap;
  text-decoration: none;
  cursor: pointer;
}

.tabs > a:hover,
.tabs > .more:hover {
  color: var(--p-text-color);
}

.tabs > a[aria-current],
.tabs > .more.current {
  border-bottom-color: var(--p-primary-color);
  color: var(--p-text-color);
}

/* Not built yet (or every built page turned off): grey and inert. surface-500 is 4.1:1 on surface-950; WCAG 1.4.3
   exempts inactive controls, and the state is also in words (title, sr-only text). */
.tabs > .off,
.sub-tabs .off {
  color: var(--p-surface-500);
  cursor: not-allowed;
}

.tabs > [hidden] {
  display: none;
}

/* The user put the group tabs at the bottom (wide windows; phones always have them there). */
/* The holder in App.vue is what sticks: a sticky element cannot leave its parent's box. */
.tabs.bottom {
  margin: 0;
  padding: 0 var(--gutter);
  border-top: 1px solid var(--p-surface-800);
  border-bottom: 0;
  background: var(--p-surface-950);
}

.tabs.bottom > a,
.tabs.bottom > .off,
.tabs.bottom > .more {
  border-top: 2px solid transparent;
  border-bottom: 0;
}

/* Not a tab: a rule keeps it apart from them. */
.tabs > .more.edit {
  border-inline-start: 1px solid var(--p-content-border-color);
}

.tabs.bottom > a[aria-current],
.tabs.bottom > .more.current {
  border-top-color: var(--p-primary-color);
}

/* Positioned, so the sr-only text of a grey tab scrolls with the row instead of widening the page. */
.sub-tabs {
  position: relative;
  display: flex;
  gap: 0.375rem;
  padding: 0.625rem 0;
  overflow-x: auto;
  scrollbar-width: none;
  mask-image: linear-gradient(to right, transparent, #000 2rem, #000 calc(100% - 2rem), transparent);
}

.sub-tabs.at-start {
  mask-image: linear-gradient(to right, #000 calc(100% - 2rem), transparent);
}

.sub-tabs.at-end {
  mask-image: linear-gradient(to right, transparent, #000 2rem);
}

.sub-tabs.at-start.at-end {
  mask-image: none;
}

/* At the bottom: above the group tabs (teleported after them, so moved up by order). */
.sub-tabs.bottom {
  order: -1;
  padding: 0.5rem var(--gutter);
  border-top: 1px solid var(--p-surface-800);
  background: var(--p-surface-950);
}

.sub-tabs a,
.sub-tabs .off {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  flex: none;
  padding: 0.3125rem 0.75rem;
  /* A faint outline (prototype s700): the words name the tab, and the current one has its own fill and color. */
  border: 1px solid var(--p-surface-700);
  border-radius: 999px;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  white-space: nowrap;
  text-decoration: none;
}

.sub-tabs a:hover {
  background: var(--p-surface-800);
  color: var(--p-text-color);
}

.sub-tabs a[aria-current] {
  background: var(--p-surface-800);
  border-color: var(--p-primary-color);
  /* On a light theme the primary on surface-800 falls under 4.5:1; one step darker reads (color-scheme: themes.ts). */
  color: light-dark(var(--p-primary-600), var(--p-primary-color));
}

/* Below 600px: the status lights give way to the warning button, and the group tabs become a bottom bar. The icon
   buttons stay beside the name; status, warning and simulate take the second line. After the container rules above,
   so it wins over them. */
@media (max-width: 599.98px) {
  .bar-top {
    gap: 0 0.5rem;
  }

  .bar-tools {
    display: contents;
  }

  .bar-tools > * {
    order: 1;
  }

  /* The break itself is the gap between the lines. */
  .bar-break {
    display: block;
    order: 2;
    flex-basis: 100%;
    height: 0.5rem;
  }

  .bar-status {
    flex-basis: auto;
  }

  .bar-status,
  .bar-tools > .problem,
  .bar-tools > .simulate-open {
    order: 3;
  }

  .obs-out:not(:first-child) {
    padding-left: 0.375rem;
  }

  .bar-status > .light {
    display: none;
  }

  .problem {
    display: inline-flex;
  }

  .tabs {
    position: fixed;
    right: 0;
    bottom: 0;
    left: 0;
    z-index: 5;
    gap: 0;
    margin: 0;
    padding: 0.25rem 0.25rem calc(0.25rem + env(safe-area-inset-bottom));
    border-top: 1px solid var(--p-surface-800);
    border-bottom: 0;
    background: var(--p-surface-900);
  }

  .tabs > a,
  .tabs > .off,
  .tabs > .more {
    flex: 1 1 0;
    min-width: 0;
    flex-direction: column;
    gap: 0.125rem;
    padding: 0.375rem 0.25rem;
    border-bottom: 0;
    font-size: 0.75rem;
  }

  .tabs > a i,
  .tabs > .off i,
  .tabs > .more i {
    font-size: 1.125rem;
  }

  .tabs > a[aria-current],
  .tabs > .more.current {
    color: var(--p-primary-color);
  }

  /* A waiting count sits on the icon's top right, as the prototype's bottom bar, not as a third stacked line. */
  .tabs > a {
    position: relative;
  }

  .tabs > a :deep(.pending-count) {
    position: absolute;
    top: 0.125rem;
    left: 55%;
    margin: 0;
    line-height: normal;
  }

  /* The category row scrolls edge to edge; its first item lines up with the page. */
  .sub-tabs {
    margin: 0 calc(-1 * var(--gutter));
    padding-inline: var(--gutter);
    scroll-padding-inline: var(--gutter);
  }
}

/* The logo stands for the name (screen readers still hear it) on the smallest phones (about 375px and below) and, at a
   large text size, on a wide bar too small for one row with it (never at 100%, where 44rem is not over 832px). */
@container top ((max-width: 21rem) or ((width > 832px) and (max-width: 44rem))) {
  .brand-name {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
}

/* Smallest phones: the warning and simulate join the icon buttons, so no button wraps alone. After the phone rules, so
   it wins. */
@container top (max-width: 21rem) {
  /* At 320px five buttons and the logo need 286px of a 280px line; tighter spacing keeps the stop on it, with a few
     pixels to spare for a button drawn a little wider. */
  .bar-top {
    column-gap: 0.25rem;
  }

  .estop {
    margin-left: 0.25rem;
  }

  .estop::before {
    left: -0.25rem;
  }

  /* The name is off screen, so the logo needs no gap to it. */
  .brand {
    gap: 0;
  }

  .bar-tools > .problem,
  .bar-tools > .simulate-open {
    order: 1;
  }
}
</style>

<!-- Not scoped: the popup menu is appended to the body. -->
<style>
/* Three columns, as the prototype; arrow keys still step through the items in order. */
.tabs-more .p-menu-list {
  display: grid;
  grid-template-columns: repeat(3, auto);
  max-width: calc(100vw - 1rem);
}

.modes-more.p-menu {
  display: flex;
  flex-direction: column;
  max-width: calc(100vw - 1rem);
}

.modes-more .p-menu-start {
  display: grid;
  gap: 0.375rem;
  padding: 0.375rem 0.375rem 0;
}

.modes-more .modes-search {
  min-width: 0;
  max-width: 100%;
}

.modes-more .modes-none {
  margin: 0;
  padding: 0.375rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  text-align: center;
}

.modes-more .p-menu-list {
  min-height: 0;
  overflow-y: auto;
  overscroll-behavior: contain;
}

.tabs-more .p-menu-item-label {
  white-space: nowrap;
}

.tabs-more .p-menu-separator,
.tabs-more .edit {
  grid-column: 1 / -1;
}
</style>
