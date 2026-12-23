<template>
  <!-- The layout of every full page (usage in page.ts). -->
  <main ref="root">
    <!-- Title and page tabs stay under the app bar while the page scrolls (wide and tall enough windows). -->
    <div ref="top" class="page-top" :class="{ pinned, 'head-focus': headFocus }">
    <!-- The page tab's name and icon; home is the 首頁 tab or Alt+←, so there is no back button. -->
    <header class="page-header" @focusin="onHeadFocus" @focusout="headFocus = false">
      <!-- Icon and title stay side by side; a long status line stays one line under the title (cut short). -->
      <div class="title">
        <span v-if="icon" class="badge" :class="`tint-${tint}`" aria-hidden="true"><i :class="icon"></i></span>
        <div class="heading">
          <h1 ref="titleEl" tabindex="-1">{{ heading }}</h1>
          <!-- One line on what the page holds now (e.g. the scene on air); no line on pages without one. -->
          <span v-if="status" class="status" :title="status">{{ status }}</span>
          <!-- A control under the title (a jump link); it stays on short windows. -->
          <slot name="under-title" />
        </div>
      </div>
      <!-- The page's main buttons, then where its overlay is in OBS, at the right end. On a narrow page with page tabs
           they move under the tabs, so the tabs stay put between pages with and without them. -->
      <Teleport defer :to="`#${barId}`" :disabled="!barBelow">
      <div v-if="$slots.actions || showChip" class="page-end" :class="{ 'chip-first': route.path === '/credits' }">
        <!-- Phones: the buttons after the first one wait behind ⋯ (pages with their own `narrow-only` menu keep it). -->
        <div v-if="$slots.actions" ref="actionsEl" class="actions" :class="{ open: moreOpen }" @click="onAction">
          <slot name="actions" />
          <button ref="toggleEl" type="button" class="act-toggle" :aria-label="t('appBar.moreActions')" :aria-expanded="moreOpen" @click.stop="moreOpen = !moreOpen">
            <i class="pi pi-ellipsis-v" aria-hidden="true"></i>
          </button>
        </div>
        <ObsStatusLink v-if="showChip" :overlay="`/overlay/${overlay}/`" />
      </div>
      </Teleport>
    </header>
    <!-- Third level: the other pages of this page's category, when it has more than one. -->
    <nav v-if="pageTabs.length > 1" ref="pageTabsEl" class="page-tabs tab-row" :class="{ 'group-row': !category, 'at-start': pageSide.atStart.value, 'at-end': pageSide.atEnd.value }" v-on="pageSide.on" @click.capture="pageSide.click" :aria-label="rowLabel">
      <template v-for="p in pageTabs" :key="p.path">
        <span v-if="isGrey(p)" class="off" aria-disabled="true" :title="t('home.unbuilt')">
          {{ t(p.tabLabel ?? p.label) }}<span class="sr-only">{{ t('home.unbuilt') }}</span>
        </span>
        <RouterLink v-else :to="p.path" @click="navOpened.path = p.path">
          <span class="tab-label" :data-label="t(p.tabLabel ?? p.label)">{{ t(p.tabLabel ?? p.label) }}</span>
        </RouterLink>
      </template>
    </nav>
    <div :id="barId" class="page-bar"></div>
    </div>
    <!-- The page's feature needs Twitch or OBS and it is down: one notice per service, with a way to fix it. -->
    <p v-for="s in down" :key="s" role="status" class="banner error page">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>{{ t('services.banner', { service: SERVICE_NAMES[s] }) }}</span>
      <RouterLink :to="{ path: '/settings/connections', hash: `#${s}` }" class="p-button p-button-sm p-button-secondary">{{
        t('services.connect')
      }}</RouterLink>
    </p>
    <!-- Signed in, but without the Twitch scopes this page's feature needs: a way to grant them (prototype
         `.notice.need-scope`; the picker it opens lists the scopes). -->
    <p v-if="missing.length" role="status" class="banner perm page">
      <i class="pi pi-key" aria-hidden="true"></i>
      <span>{{ t('features.scopes.needed', { name: t(`features.${featureOfPage(route.path)!.id}.name`) }) }}</span>
      <span v-if="grantFailed" role="alert">{{ grantFailed }}</span>
      <Button :label="t('features.scopes.choose')" size="small" @click="grant" />
    </p>
    <!-- Prototype only: the old file asks for these permissions on pages that stay usable. -->
    <p v-if="demoNeed && !missing.length" role="status" class="banner perm page">
      <i class="pi pi-key" aria-hidden="true"></i>
      <span>{{ t('features.scopes.needed', { name: demoNeed.name }) }}</span>
      <Button :label="t('features.scopes.choose')" size="small" @click="grantDemo" />
    </p>
    <!-- Sticky, so a failed setting further down the page still shows its error. -->
    <p v-if="error" role="alert" class="page-error">{{ error }}</p>
    <!-- The prototype's sec-head: what the page is for on the left, where its overlay is in OBS on the right. -->
    <div v-if="intro != null" class="sec-head">
      <p v-if="intro">{{ intro }}</p>
      <ObsStatusLink v-if="overlay" class="intro-chip" :overlay="`/overlay/${overlay}/`" />
    </div>
    <slot />
  </main>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, onBeforeUnmount, onMounted, ref, useId, watch, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import { errorMessage } from '../../../src/i18n'
import { ApiError } from '../../../src/admin/api'
import { useDrawer } from '../../../src/admin/drawer'
import { useFittingTables } from '../../../src/admin/fitTables'
import { featureOfPage, servicesOf, useModules } from '../../../src/admin/features'
import { TILES } from '../../../src/admin/tiles'
import { servicesDown, twitchOverview } from '../../../src/admin/status'
import { missingScopes, requestScopes, signIn } from '../../../src/admin/scopes'
import { DEMO_NEEDS, granted } from './demoScopes'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import { keepFocus, navOpened, turnedOn } from '../../../src/admin/page'
import { categoryOf, groupOf, isGrey, revealCurrentTab, tabPage } from '../../../src/admin/tabs'
import { useSideScroll } from './sideScroll'

const props = defineProps<{
  /** For a page that is not a page tab (settings); a page tab is titled with its own name. */
  title?: string
  /** The home tile this page belongs to, for its icon's color when the page tab has none (settings, not found). */
  tile?: string
  /** The line under the title: what this page holds now, e.g. 目前場景：聊天; nothing on pages without one. */
  status?: string
  /** The page's one overlay (`/overlay/<overlay>/`), whose place in OBS the header shows; a page with several
   * puts each status by its own overlay instead. */
  overlay?: string
  /** A line atop the content on what the page is for; the overlay's OBS chip moves beside it from the header ('' for
   * the chip alone). */
  intro?: string
  /** A part of its feature that works without OBS (background music's playlists and library): no OBS notice. */
  withoutObs?: boolean
  /** A page of local data (觀眾清單, 自訂身分組): no Twitch or permission notice; what needs Twitch says so itself. */
  withoutTwitch?: boolean
}>()

const { t } = useI18n()
const route = useRoute()
// The old file has no chip on these two (their overlay is the check-in card's, already shown on 打卡 itself).
const NO_CHIP = new Set(['/card-style', '/checkin-rules'])
const showChip = computed(() => !!props.overlay && props.intro == null && !NO_CHIP.has(route.path))
const { error } = useDrawer()
const root = ref<HTMLElement>()
useFittingTables(root)
const look = computed(() => TILES.find((tile) => tile.id === props.tile))
const page = computed(() => tabPage(route.path))
// Two pages the old prototype titles after their section, not their own tab.
const SECTION_TITLES: Record<string, string> = { '/chat-log': 'modules.names.chat', '/commands': 'modules.names.bot', '/commands-other': 'modules.names.bot' }
const heading = computed(() => (SECTION_TITLES[route.path] ? t(SECTION_TITLES[route.path]!) : page.value ? t(page.value.label) : props.title))
const icon = computed(() => page.value?.icon ?? page.value?.soon?.icon ?? look.value?.icon)
// The page's own color first (the prototype's page header can differ from its home tile); grey while not built.
const tint = computed(() => (page.value && isGrey(page.value) ? 'muted' : (page.value?.tint ?? look.value?.tint ?? 'muted')))
// Each page has its own document title (WCAG 2.4.2); leaving gives the app's name back.
watchEffect(() => (document.title = heading.value ? `${heading.value} – ${t('app.name')}` : t('app.name')))
onBeforeUnmount(() => (document.title = t('app.name')))
const titleEl = ref<HTMLElement>()
const { hidden } = useModules()
const category = computed(() => categoryOf(route.path))
// The pages beside this one: its category's, or its group's when the group has no categories (the path has no second
// row for them).
const group = computed(() => groupOf(route.path))
const siblings = computed(() => category.value?.pages ?? (group.value?.categories ? [] : (group.value?.pages ?? [])))
const pageTabs = computed(() => siblings.value.filter((p) => !hidden.value.has(p.path)))
// Narrow as the cards' container query (view, 45rem), or too narrow for the header's buttons and chip beside the title
// (a long title or many buttons): they would wrap under the title there.
const barId = `page-bar-${useId()}`
const narrowView = ref(false)
const contentWidth = (el: HTMLElement) => {
  const old = el.style.width
  el.style.width = 'max-content'
  const width = el.getBoundingClientRect().width
  el.style.width = old
  return width
}
const setNarrowView = () => {
  const el = top.value
  if (!el) return
  const rem = parseFloat(getComputedStyle(document.documentElement).fontSize)
  const header = el.querySelector<HTMLElement>('.page-header')
  const badge = header?.querySelector<HTMLElement>('.title > .badge')
  const end = el.querySelector<HTMLElement>('.page-end')
  // The title's own words, not its status line, which is cut short instead; the badge and the header both have a 1rem
  // gap. The end sits in the page bar as a block, so it is measured at its content's width.
  const words = document.createRange()
  if (titleEl.value) words.selectNodeContents(titleEl.value)
  const titleWidth = (badge ? badge.getBoundingClientRect().width + rem : 0) + words.getBoundingClientRect().width
  const crowded = !!header && !!titleEl.value && !!end && titleWidth + rem + contentWidth(end) > header.clientWidth
  narrowView.value = el.clientWidth <= 45 * rem || crowded
}
const barBelow = computed(() => narrowView.value && pageTabs.value.length > 1)
// Moving the buttons under the tabs (or back) takes the focus from the one that has it: it gets it back.
watch(barBelow, async () => {
  const at = document.activeElement
  if (at instanceof HTMLElement && actionsEl.value?.contains(at)) await keepFocus(() => at)
})
const rowLabel = computed(() => (category.value ? t(`nav.categories.${category.value.id}`) : group.value ? t(`nav.groups.${group.value.id}`) : ''))
const SERVICE_NAMES = { twitch: 'Twitch', obs: 'OBS' }
const down = computed(() => {
  const f = featureOfPage(route.path)
  return f ? servicesOf(f.id).filter((s) => servicesDown[s] && !(s === 'obs' && props.withoutObs) && !(s === 'twitch' && props.withoutTwitch)) : []
})
// Only while signed in: signed out, the Twitch notice above already covers it.
const missing = computed(() => {
  const f = featureOfPage(route.path)
  return f && !props.withoutTwitch && twitchOverview.value?.status.state === 'signed_in' ? missingScopes(f) : []
})
const router = useRouter()
const demoNeed = computed(() => {
  const need = DEMO_NEEDS[route.path]
  return need && !granted.has(need.name) ? need : undefined
})
// The app's own way to ask: the picker, then the sign-in code on the connections page.
async function grantDemo() {
  const need = demoNeed.value!
  if (await signIn(need.scopes)) {
    granted.add(need.name)
    await router.push({ path: '/settings/connections', hash: '#twitch' })
  }
}
const grantFailed = ref('')
async function grant() {
  grantFailed.value = ''
  try {
    await requestScopes(missing.value, router)
  } catch (e) {
    grantFailed.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
  }
}

// The pinned block's height (0 when the window is too small to pin it) is --page-top-h, so the error bar, focused
// elements and anchor targets land below it instead of under it. The height needed is counted in text sizes (672px at
// 100%, 1008px at 150%), which a media query cannot see; a new text size resizes the block, so the observer runs this.
const top = ref<HTMLElement>()
const pinned = ref(false)
// Only focus the user moves: the page's own focus on opening would hold the title out for the whole visit.
const headFocus = ref(false)
let opened = false
function onHeadFocus(e: FocusEvent) {
  headFocus.value = opened && (e.target as Element).matches(':focus-visible')
}
onMounted(() => setTimeout(() => (opened = true)))
const setTopHeight = () => {
  const el = top.value
  if (!el) return
  const root = document.documentElement
  // The path bar (NavCrumb) reaches the page tabs from anywhere, so nothing pins it: the title and the page tabs scroll with the page.
  // The pinning code below stays as in the app, which still pins, so the copy stays diffable.
  pinned.value = false
  // With page tabs, only they stay pinned: the title above them slides under the app bar (--page-head-h).
  const tabs = el.querySelector<HTMLElement>('.page-tabs')
  const head = pinned.value && tabs ? Math.max(0, tabs.getBoundingClientRect().top - el.getBoundingClientRect().top - 8) : 0
  root.style.setProperty('--page-head-h', `${head}px`)
  root.style.setProperty('--page-top-h', `${pinned.value ? el.offsetHeight - head : 0}px`)
}
// The notices under it (a service down, missing scopes) are --page-notes-h, so a page sized to the window (ScenesPage,
// ObsSourcesPage) leaves room for them. They come and go with the services, which resizes neither the pinned block nor
// the window, hence the watch; a resize or a new text size can rewrap them.
const setNotesHeight = () => {
  const notes = [...(root.value?.querySelectorAll<HTMLElement>(':scope > .banner.page') ?? [])]
  const height = notes.reduce((sum, el) => sum + el.offsetHeight + (parseFloat(getComputedStyle(el).marginBottom) || 0), 0)
  document.documentElement.style.setProperty('--page-notes-h', `${height}px`)
}
watch([down, missing, demoNeed, grantFailed], setNotesHeight, { flush: 'post' })
// Also on resize: a narrower window can leave the current page tab past the edge.
const observer =
  typeof ResizeObserver === 'undefined'
    ? null
    : new ResizeObserver(() => {
        setNarrowView()
        setTopHeight()
        setNotesHeight()
        revealPageTab()
      })
// A later page tab may start past the row's right edge on a narrow window: scroll the row (not the page) to it, also
// when one page component serves several tabs (/music, /music-playlists, /music-library) and is not mounted again.
const pageTabsEl = ref<HTMLElement>()
const pageSide = useSideScroll(pageTabsEl)
const revealPageTab = () => {
  revealCurrentTab(pageTabsEl.value)
  pageSide.check()
}
const actionsEl = ref<HTMLElement>()
const toggleEl = ref<HTMLElement>()
const moreOpen = ref(false)
function onAction(e: MouseEvent) {
  if (moreOpen.value && (e.target as Element).closest('.p-button')) {
    moreOpen.value = false
    // The button just used is hidden again: keep the keyboard on ⋯ unless the action moved it (a dialog, a drawer).
    if (actionsEl.value?.contains(document.activeElement)) toggleEl.value?.focus()
  }
}
const onOutside = (e: Event) => {
  if (!actionsEl.value?.contains(e.target as Node)) moreOpen.value = false
}
const onEscape = (e: KeyboardEvent) => {
  if (e.key !== 'Escape' || !moreOpen.value) return
  moreOpen.value = false
  toggleEl.value?.focus()
}
onMounted(() => {
  document.addEventListener('click', onOutside)
  document.addEventListener('keydown', onEscape)
})
onBeforeUnmount(() => {
  document.removeEventListener('click', onOutside)
  document.removeEventListener('keydown', onEscape)
})
watch(() => route.path, revealPageTab, { flush: 'post' })
// The next page tab's title or buttons may need another room at the same height, which the observer does not see.
watch([() => route.path, heading, showChip], setNarrowView, { flush: 'post' })
onMounted(() => {
  revealPageTab()
  setTopHeight()
  setNotesHeight()
  if (top.value) observer?.observe(top.value)
  addEventListener('resize', setTopHeight)
  addEventListener('resize', setNotesHeight)
})
onBeforeUnmount(() => {
  observer?.disconnect()
  removeEventListener('resize', setTopHeight)
  removeEventListener('resize', setNotesHeight)
  document.documentElement.style.removeProperty('--page-top-h')
  document.documentElement.style.removeProperty('--page-head-h')
  document.documentElement.style.removeProperty('--page-notes-h')
})

// A page just turned on from its turned-off notice focuses its title (turnedOn). A hash names a section to land on (it
// needs tabindex="-1"); a page opened from a category or page tab keeps the keyboard there (navOpened); otherwise the
// first button in the header takes focus, else the title.
onMounted(() => {
  if (turnedOn.path === route.path) {
    turnedOn.path = ''
    return titleEl.value?.focus()
  }
  const target = route.hash ? document.getElementById(decodeURIComponent(route.hash.slice(1))) : null
  const fromNav = navOpened.path === route.path
  navOpened.path = ''
  const kept = fromNav && document.activeElement !== document.body && document.activeElement?.isConnected
  if (kept && !target) return
  const tab = fromNav ? root.value?.querySelector<HTMLElement>('.page-tabs [aria-current="page"]') : null
  // The first one shown: a narrow layout may hide some (CheckinsPage moves them into a menu).
  const actions = [...(root.value?.querySelectorAll<HTMLElement>('.page-top .actions button:not(:disabled)') ?? [])]
  const first = target ?? tab ?? actions.find((b) => b.offsetParent) ?? actions[0]
  first?.focus()
  // None, or one that is not shown and so takes no focus.
  if (!first || document.activeElement !== first) titleEl.value?.focus()
})
</script>

<style scoped>
/* One width for the whole page, title, tabs and notices included, kept at the left: on a wide window, opening or closing
   the chat panel only changes the room to the right, and nothing on the page moves. */
main {
  max-width: 72rem;
  margin-inline: 0;
}

/* Room between the title or tabs and the page. Padding, not margin: --page-top-h is this block's offsetHeight,
   which counts padding only, so a pinned block still covers what scrolls under it. */
.page-top {
  padding-bottom: 1rem;
}

/* Short or narrow windows (setTopHeight) let it scroll away to keep room for the page. */
.page-top.pinned {
  position: sticky;
  top: calc(var(--appbar-h, 0px) - var(--page-head-h, 0px));
  z-index: 2;
  margin-top: -0.5rem;
  padding-top: 0.5rem;
  background: var(--p-surface-950);
}

/* A keyboard user on a header control sees it: the title comes back out from under the app bar. */
.page-top.pinned.head-focus {
  top: var(--appbar-h, 0px);
}

.page-header {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
}

.page-header h1 {
  margin: 0;
  font-size: 1.3125rem;
  line-height: 1.3;
}

.page-header h1:focus {
  outline: none;
}

.title {
  display: flex;
  flex: 1 1 auto;
  align-items: center;
  gap: 1rem;
  min-width: 0;
}

/* As tall as a title with a line under it (h1 1.3125rem × 1.3 + a 24px link) on every page, so the page tabs stay put
   when moving between pages with and without that line. */
.heading {
  display: flex;
  flex: 1 1 auto;
  flex-direction: column;
  justify-content: center;
  min-width: 0;
  min-height: 3.25rem;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.act-toggle {
  display: none;
}

@media (max-width: 600px) {
  .actions:not(:has(:deep(.narrow-only))) > :deep(.p-button ~ .p-button) {
    display: none;
    order: 2;
  }

  .actions.open:not(:has(:deep(.narrow-only))) > :deep(.p-button ~ .p-button) {
    display: inline-flex;
  }

  .actions:not(:has(:deep(.narrow-only))):has(:deep(.p-button ~ .p-button)) > .act-toggle {
    display: inline-grid;
    order: 1;
    place-items: center;
    width: 2.5rem;
    border: 0;
    border-radius: 6px;
    background: var(--p-surface-800);
    color: inherit;
    cursor: pointer;
  }
}

/* The tabs themselves look as every underlined tab row (`.tab-row`, style.css). Positioned, so the sr-only text of a
   grey tab scrolls with the row instead of widening the page. */
/* One line that scrolls sideways (a mouse drags it); a fade at either edge says there is more that way. */
.page-tabs {
  position: relative;
  margin-top: 0.75rem;
  overflow-x: auto;
  scrollbar-width: none;
  mask-image: linear-gradient(to right, transparent, #000 2rem, #000 calc(100% - 2rem), transparent);
}

.page-tabs.at-start {
  mask-image: linear-gradient(to right, #000 calc(100% - 2rem), transparent);
}

.page-tabs.at-end {
  mask-image: linear-gradient(to right, transparent, #000 2rem);
}

.page-tabs.at-start.at-end {
  mask-image: none;
}

/* Not built yet: grey and inert (same contrast note as the app bar). */
.page-tabs .off {
  color: var(--p-surface-500);
  cursor: not-allowed;
}

.badge {
  display: grid;
  flex: none;
  place-items: center;
  width: 2.8rem;
  height: 2.8rem;
  border-radius: 6px;
  font-size: 1.125rem;
}

/* The old file's header chip takes the page's text size and the buttons' height. */
.page-end > .obs-status {
  align-self: stretch;
  font-size: 1rem;
}

/* The old credits page puts its chip before the buttons. */
.page-end.chip-first > .obs-status {
  order: -1;
}

.page-end {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  margin-left: auto;
}

.status {
  overflow: hidden;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  line-height: 1.25;
  /* One line, so the title is as tall on every page and the page tabs stay put; it takes the room the title has and
     never pushes the header's buttons onto a line of their own. */
  contain: inline-size;
  text-overflow: ellipsis;
  white-space: nowrap;
}

/* A narrow page has no room for the whole line, and a touch screen no tooltip to read the rest in: two lines. */
@container view (max-width: 45rem) {
  .status {
    display: -webkit-box;
    white-space: normal;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }
}

/* Under the page tabs: the header's buttons and chip from the line's start. */
.page-bar:not(:empty) {
  margin-top: 0.75rem;
}

.page-bar > .page-end {
  margin-left: 0;
}

/* The chip goes to the line's far end, under the line on a narrow page. */
.sec-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  margin-bottom: 0.75rem;
}

.sec-head > p {
  flex: 1 1 16rem;
  max-width: none;
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.intro-chip {
  margin-left: auto;
}

/* As wide as the page, like the cards under them (main's paragraphs otherwise stop at 48rem). */
.page-error {
  max-width: none;
}

/* Short windows (760px or less): a smaller title and icon, and closer tabs. */
@media (max-height: 760px) {
  .page-header h1 {
    font-size: 1.125rem;
  }

  .heading {
    min-height: 3rem;
  }

  .badge {
    width: 2rem;
    height: 2rem;
    font-size: 1rem;
  }

  /* Room for the page: the summary line goes. */
  .status {
    display: none;
  }

  .page-tabs {
    margin-top: 0.375rem;
  }

  .page-tabs a,
  .page-tabs .off {
    padding: 0.375rem 0.75rem;
  }
}

.page-error {
  position: sticky;
  top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px));
  z-index: 1;
  padding: 0.5rem 0.75rem;
  border-radius: 6px;
  background: var(--p-surface-800);
}

/* A phone's second row (the app bar) already lists a group's pages. */
@media (max-width: 599.98px) {
  .page-tabs.group-row {
    display: none;
  }
}
</style>
