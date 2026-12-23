<template>
  <Teleport to="#skip-links" :disabled="!skipLinks">
    <a href="#tiles" class="skip-link" @click.prevent="focusTiles">{{ t('home.skip') }}</a>
  </Teleport>
  <div class="layout">
    <main>
      <UpdateNotice @read="updateRead = true" @dismissed="keepFocus(firstTile)" />
      <header v-show="updateRead" ref="topEl" class="top">
        <!-- The app bar shows the name; the status lights and settings live there too. -->
        <h1 class="sr-only">{{ t('app.name') }}</h1>
        <div class="stage-switch">
          <h2 id="stage-heading" class="sr-only">{{ t('stage.title') }}</h2>
          <div class="tab-row stage-tabs" role="group" aria-labelledby="stage-heading">
            <button v-for="s in STAGES" :key="s" type="button" :aria-pressed="shownStage === s" @click="pickStage(s)">
              <i :class="STAGE_ICONS[s]" aria-hidden="true"></i>
              <span class="tab-label" :data-label="t(`stage.${s}`)">{{ t(`stage.${s}`) }}</span>
            </button>
          </div>
          <template v-if="stage.manual.value">
            <span class="manual">{{ t(`stage.${shownStage}`) }}{{ t('home.stagePage') }} · {{ t('stage.manual') }}</span>
            <Button :label="t('stage.backToAuto')" size="small" text @click="stage.backToAuto()" />
          </template>
          <!-- 下播後: show the numbers, mask them, or fold the whole home away (no number anxiety). -->
          <template v-if="shownStage === 'after'">
            <span id="numbers-heading" class="sr-only">{{ t('home.numbers.label') }}</span>
            <SelectButton
              :model-value="numbers.mode"
              :options="NUMBER_MODES"
              :option-label="(m: NumbersMode) => t(`home.numbers.${m}`)"
              :allow-empty="false"
              aria-labelledby="numbers-heading"
              @update:model-value="(mode: NumbersMode) => saveNumbers({ mode })"
            />
          </template>
        </div>
        <div class="lights">
          <Button
            v-if="!arranging"
            ref="arrangeButton"
            :label="t('home.arrange')"
            icon="pi pi-pencil"
            severity="secondary"
            :disabled="!modules"
            @click="enterArrange"
          />
        </div>
      </header>
      <!-- 今天播: which settings profile to stream with (開播前), and what the last switch did. -->
      <div v-if="shownStage === 'before' && profiles.list.length > 1" class="pf-pick" role="group" :aria-label="t('appBar.pickProfile')">
        <b>{{ t('appBar.today') }}</b>
        <Button
          v-for="p in profiles.list"
          :key="p.name"
          :label="p.name"
          size="small"
          :severity="p.name === profiles.active ? undefined : 'secondary'"
          :aria-pressed="p.name === profiles.active"
          @click="useProfile(p.name)"
        />
        <RouterLink to="/settings/profiles">{{ t('appBar.manage') }}</RouterLink>
      </div>
      <ProfileDone />
      <p v-if="templateError" role="alert">{{ errorMessage(templateError) }}</p>

      <section id="tiles" ref="tilesEl" tabindex="-1" :aria-label="t('home.tiles')">
        <!-- The tiles wait for the update notice too, so its arrival moves nothing. -->
        <p v-if="!modules || !updateRead">{{ loadFailed ? t('home.loadFailed') : t('app.loading') }}</p>
        <!-- One per stage: a save still running for another stage cannot move focus or announce here. -->
        <ArrangeTiles
          v-else-if="arranging"
          :key="shownStage"
          :saved="savedTiles[shownStage]"
          :defaults="stageDefaults(shownStage)"
          :save="saveTiles"
          :modules="modules"
          :name="moduleName"
          :lines="linesInArrange"
          :masked="maskedInArrange"
          :stage-name="t(`stage.${shownStage}`)"
          :hidden="dockedTiles"
          @done="leaveArrange"
        />
        <div v-else-if="folded" class="block folded">
          <p>{{ t('home.numbers.folded') }}</p>
          <Button :label="t('home.numbers.peek')" severity="secondary" @click="peek = true" />
        </div>
        <div v-else-if="!tiles.length" class="stack">
          <p>{{ t('home.empty') }}</p>
          <Button :label="t('home.arrange')" icon="pi pi-pencil" severity="secondary" data-drawer-arrange @click="enterArrange" />
        </div>
        <ul v-else class="plain tiles">
          <li v-for="tile in tiles" :key="tile.id" :class="sizeOf(tile) && `size-${sizeOf(tile)}`">
            <!-- Things to fix, each linking to the page that fixes it; the block shows only when it has some. -->
            <section v-if="tile.id === 'pending'" aria-labelledby="pending-heading">
              <h2 id="pending-heading" class="sr-only">{{ t('home.blocks.pending') }}</h2>
              <ul class="plain pending-grid">
                <li v-for="p in pending" :key="p.id">
                  <button v-if="p.drawer" type="button" class="pending-item" @click="toggle(p.drawer, $event.currentTarget)">
                    <i :class="p.icon" aria-hidden="true"></i><span>{{ p.text }}</span><i class="pi pi-angle-right" aria-hidden="true"></i>
                  </button>
                  <RouterLink v-else :to="p.to!" class="pending-item" :class="{ info: p.id === 'songs:review' }">
                    <i :class="p.icon" aria-hidden="true"></i><span>{{ p.text }}</span><i class="pi pi-angle-right" aria-hidden="true"></i>
                  </RouterLink>
                </li>
              </ul>
            </section>
            <StageCard v-else-if="tile.id === 'checklist'" part="checklist" :stage="stage" />
            <!-- 本場直播, 本場摘要, 還沒處理的兌換 and 事件流: a small tile that opens in place into its block, and back. -->
            <HomeTile
              v-else-if="tile.id in EXPANDS && !opened.has(tile.id)"
              :id="tile.id"
              :name="moduleName(tile.id)"
              :icon="tile.icon"
              :tint="tile.tint"
              :line="lines[tile.id] ?? { state: 'loading' }"
              :expanded="false"
              :controls="`block-${tile.id}`"
              :data-expand="tile.id"
              :maskable="maskableNumber(tile.id)"
              :masked="maskedNumber(tile.id)"
              :immediate="masking || (tile.id !== 'feed' && shownStage === 'after')"
              @click="openBlock(tile.id)"
              @toggle-number="toggleNumber(tile.id)"
            />
            <StageCard v-else-if="tile.id === 'stats' || tile.id === 'summary'" :id="`block-${tile.id}`" part="session" :stage="stage" :maskable="masking" :masked="maskedNumber" @toggle-number="toggleNumber">
              <template #actions><BlockClose :name="moduleName(tile.id)" :expand-id="tile.id" @close="closeBlock(tile.id)" /></template>
            </StageCard>
            <section v-else-if="tile.id === 'fulfill'" id="block-fulfill" class="block" aria-labelledby="fulfill-heading">
              <div class="block-head">
                <h2 id="fulfill-heading">{{ moduleName('fulfill') }}</h2>
                <!-- 下播後 with numbers masked: the count is masked as on its small tile, and shows on a press, with the
                     list (its rows can be counted). -->
                <button v-if="maskableNumber('fulfill')" type="button" class="count-toggle" :aria-label="fulfillToggle" @click="toggleNumber('fulfill')">
                  {{ t('home.unfulfilledCount', { n: maskedNumber('fulfill') ? MASKED : waiting }) }}
                </button>
                <RouterLink v-if="waiting" to="/redemptions" :aria-label="masking ? t('app.labelled', { label: t('home.unfulfilledAll'), value: moduleName('fulfill') }) : undefined">{{ masking ? t('home.unfulfilledAll') : t('home.unfulfilledCount', { n: waiting }) }}</RouterLink>
                <BlockClose :name="moduleName('fulfill')" expand-id="fulfill" @close="closeBlock('fulfill')" />
              </div>
              <p v-if="unfulfilled.state === 'failed'" role="alert">{{ t('redemption.loadFailed') }}</p>
              <p v-else-if="unfulfilled.state === 'loading'">{{ t('app.loading') }}</p>
              <RedemptionList v-else-if="unfulfilled.state === 'ready' && !maskedNumber('fulfill')" :records="unfulfilled.items" :empty="t('home.noUnfulfilled')" layout="rows" />
            </section>
            <section v-else-if="tile.id === 'feed'" id="block-feed" class="block" aria-labelledby="feed-heading">
              <div class="block-head">
                <h2 id="feed-heading">{{ moduleName('feed') }}</h2>
                <BlockClose :name="moduleName('feed')" expand-id="feed" @close="closeBlock('feed')" />
              </div>
              <p v-if="feed.state === 'failed'" role="alert">{{ t('feed.loadFailed') }}</p>
              <p v-else-if="feed.state === 'loading'">{{ t('app.loading') }}</p>
              <template v-else-if="feed.state === 'ready'">
                <p v-if="!feed.items.length">{{ t('feed.empty') }}</p>
                <ol v-else class="plain feed-list">
                  <li v-for="(item, i) in feed.items" :key="feedKeys[i]">
                    <time :datetime="item.at">{{ formatTime(item.at) }}</time>
                    <span class="feed-text">
                      {{ feedText(item) }}
                      <RouterLink v-if="needsReview(item)" to="/songs" class="review">→ {{ t('appBar.feed.review') }}</RouterLink>
                      <span v-if="item.simulated" class="tag">{{ t('feed.test') }}</span>
                    </span>
                    <span v-if="item.result" class="feed-result">{{ feedResult(item) }}</span>
                    <Button v-if="failedPlay(item)" icon="pi pi-replay" text rounded size="small" :aria-label="t('appBar.feed.replay')" @click="replay" />
                  </li>
                </ol>
              </template>
            </section>
            <HomeTile
              v-else
              :id="tile.id"
              :name="moduleName(tile.id)"
              :icon="tile.icon"
              :tint="tile.tint"
              :line="lines[tile.id] ?? { state: 'loading' }"
              :attention="attention[tile.id]"
              :alarm="tile.id === 'mixer' && !!micState.input?.muted"
              :unbuilt="!!tile.unbuilt"
              :expanded="drawer.current.value === tile.id"
              :maskable="maskableNumber(tile.id)"
              :masked="maskedNumber(tile.id)"
              :immediate="masking || IMMEDIATE_TILES.has(tile.id)"
              @click="!tile.unbuilt && toggle(tile.id, $event.currentTarget)"
              @toggle-number="toggleNumber(tile.id)"
            >
              <!-- A few tiles act in place: the first counter, the first three sounds, the break card. -->
              <template v-if="tile.id === 'counter' && live.counters?.length" #actions>
                <Button
                  v-for="d in [-1, 1] as const"
                  :key="d"
                  :label="d < 0 ? '−1' : '+1'"
                  :aria-label="t('app.labelled', { label: d < 0 ? '−1' : '+1', value: live.counters[0].name })"
                  size="small"
                  severity="secondary"
                  @click="tileAction(stepCounter(live.counters[0].id, d))"
                />
              </template>
              <template v-else-if="tile.id === 'sound' && sounds.state === 'ready' && sounds.items.length" #actions>
                <Button v-for="s in sounds.items.slice(0, 3)" :key="s.id" :label="s.label" size="small" severity="secondary" @click="playSound(s)" />
              </template>
              <!-- The chosen mic's mute; disabled, with the reason beside it, while it cannot be used. -->
              <template v-else-if="tile.id === 'mixer'" #actions>
                <Button
                  id="tile-mute"
                  :label="t(micState.input?.muted ? 'mixer.tile.unmute' : 'mixer.tile.mute')"
                  :icon="micState.input?.muted ? 'pi pi-microphone' : 'pi pi-volume-off'"
                  :aria-pressed="!!micState.input?.muted"
                  :severity="micState.input?.muted ? 'danger' : 'secondary'"
                  :disabled="!micState.input || micBusy"
                  :aria-describedby="micState.reason ? 'mic-reason' : undefined"
                  size="small"
                  @click="toggleMic"
                />
                <!-- Read out for the disabled button; the tile's value already says it in short. -->
                <span v-if="micState.reason" id="mic-reason" class="sr-only">{{ micState.reason }}</span>
              </template>
              <template v-else-if="tile.id === 'screen-tools' && live.breakCard" #actions>
                <ToggleSwitch
                  input-id="tile-break"
                  :model-value="switches.of('break', live.breakCard.shown)"
                  @update:model-value="coverBreak"
                />
                <label for="tile-break" class="tile-switch">{{ t('screenTools.break.cover') }}</label>
              </template>
            </HomeTile>
          </li>
        </ul>
      </section>

    </main>

    <!-- Each drawer is its own component; they share this page's notice, run and busy (homeDrawer.ts). -->
    <ConnectionsDrawer v-if="seen.has('connections')" :overview="overview" :live="live" />
    <ChatDrawer v-if="seen.has('chat')" v-model:log="chatLog" :title="moduleName('chat')" :broadcaster-id="broadcasterId" :disconnected="live.status === 'failed'" />
    <AlertsDrawer v-if="seen.has('alerts')" :title="moduleName('alerts')" />
    <RedemptionDrawer v-if="seen.has('redemption')" :title="moduleName('redemption')" :recent="recent" />
    <CheckinDrawer v-if="seen.has('checkin')" :title="moduleName('checkin')" :today="checkinToday" />
    <!-- 呈現佇列 opens a drawer like the other tiles: one queue per overlay, each with its own skip and clear. -->
    <AppDrawer id="queue" :title="moduleName('queue')">
      <template #now>
        <QueueArea v-for="queueStage in QUEUE_STAGES" :key="queueStage" :stage="queueStage" :status="queueOf(queueStage)" />
      </template>
    </AppDrawer>
    <SoundDrawer v-if="seen.has('sound')" :title="moduleName('sound')" :sounds="sounds" />
    <SceneDrawer v-if="seen.has('scene')" :title="moduleName('scene')" :live="live" />
    <MixerDrawer v-if="seen.has('mixer')" :title="moduleName('mixer')" :live="live" />
    <CounterDrawer v-if="seen.has('counter')" :title="moduleName('counter')" :counters="live.counters" />
    <ScreenToolsDrawer v-if="seen.has('screen-tools')" :title="moduleName('screen-tools')" :live="live" />
    <RehearsalDrawer v-if="seen.has('rehearsal')" :title="moduleName('rehearsal')" />
    <ImageSizesDrawer v-if="seen.has('image-sizes')" :title="moduleName('image-sizes')" />
    <AppDrawer id="stream-info" :title="moduleName('stream-info')" full-page="/stream-info">
      <template #now>
        <p>{{ t('streamInfo.tile') }}</p>
      </template>
    </AppDrawer>
    <RewardsDrawer v-if="seen.has('rewards')" :title="moduleName('rewards')" />
    <PollsDrawer v-if="seen.has('polls')" :title="moduleName('polls')" />
    <CommandsDrawer v-if="seen.has('commands')" :title="moduleName('commands')" />
    <SongsDrawer v-if="seen.has('songs')" :title="moduleName('songs')" :changed="songsChanged" />
    <ShoutoutDrawer v-if="seen.has('shoutouts')" :title="moduleName('shoutouts')" :live="live" @sent="loadExtras" />
    <AvatarDrawer v-if="seen.has('avatar')" :title="moduleName('avatar')" :live="live" />
    <ViewersDrawer v-if="seen.has('viewers')" :title="moduleName('viewers')" />
    <AppDrawer id="raids" :title="moduleName('raids')" full-page="/raids">
      <template #now>
        <p>{{ t('raids.tile') }}</p>
      </template>
    </AppDrawer>
    <CreditsDrawer v-if="seen.has('credits')" :title="moduleName('credits')" :credits="credits" />
    <BgmDrawer v-if="seen.has('bgm')" :title="moduleName('bgm')" :live="live" :playlists="playlists" />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import ToggleSwitch from 'openvue/toggleswitch'
import SelectButton from 'openvue/selectbutton'
import { useToast } from 'openvue/usetoast'
import QueueArea from '../../../src/admin/QueueArea.vue'
import { QUEUE_STAGES } from '../../../src/admin/queue'
import StageCard from '../shell/StageCard.vue'
import { testSound } from '../../../src/admin/simulate'
import BlockClose from '../../../src/admin/BlockClose.vue'
import { STAGES, useStage } from '../shell/stage'
import { type Component, computed, defineAsyncComponent, nextTick, onBeforeUnmount, onMounted, provide, ref, shallowRef, watch, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'
import { clockText } from '../../../src/clock'
import { WS_RETRY_MS } from '../../../src/overlay/socket'
import { MASKED } from '../../../src/admin/units'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import RedemptionList from '../../../src/admin/RedemptionList.vue'
import { HOME_DRAWER } from '../../../src/admin/homeDrawer'
import ArrangeTiles from '../../../src/admin/ArrangeTiles.vue'
import { EMPTY_LOG, applyChat } from '../../../src/admin/chatLog'
import { useDock } from '../../../src/admin/dock'
import { useDrawer } from '../../../src/admin/drawer'
import { type Line, COUNT, arrangedTiles, EXPANDS, TILES, homeTiles, stageDefaults, type Tile } from '../../../src/admin/tiles'
import { contentKeys } from '../../../src/admin/viewHelpers'
import { errorToast, infoToast, successToast, warnToast } from '../../../src/admin/toasts'
import { type Stage } from '../shell/preStream'
import { twitchOverview } from '../../../src/admin/status'
import { reloadModules, useModules } from '../../../src/admin/features'
import { useLiveEvents } from '../../../src/admin/liveState'
import { isMasked, reveal, saveAfterNumbers, useAfterNumbers } from '../../../src/admin/afterNumbers'
import HomeTile from '../shell/HomeTile.vue'
import { obsProblems, useObsSources } from '../../../src/admin/obsSources'
import { useCheckinOutbox } from '../../../src/admin/checkinOutbox'
import { changesCheckins } from '../../../src/admin/checkins'
import { focusReturnTarget, keepFocus } from '../../../src/admin/page'
import { useSwitchValues } from '../../../src/admin/switchValues'
import { useMic } from '../../../src/admin/mixer'
import { obsReady } from '../../../src/admin/scenes'
import { stepCounter } from '../../../src/admin/counters'
import { hideBreak, showBreak } from '../../../src/admin/screenTools'
import { changesCredits, changesFeed, feedResult, feedText } from '../../../src/admin/feed'
import { changesRecords } from '../../../src/admin/redemptions'
import { modes } from '../shell/modes'
import { TOTAL_VIEWERS } from '../viewers/store'
import AvatarDrawer from '../shell/AvatarDrawer.vue'
import { botAccount } from '../shell/botAccount'
import { NEW_VIEWERS_TODAY } from '../shell/demo'
import ShoutoutDrawer from '../shell/ShoutoutDrawer.vue'
import ViewersDrawer from '../shell/ViewersDrawer.vue'
import PollsDrawer from '../shell/PollsDrawer.vue'
import ProfileDone from '../shell/ProfileDone.vue'
import { waitingMasked } from '../shell/masked'
import { profiles, useProfile } from '../shell/profiles'
import { useHomeData } from '../shell/homeData'
import { tileLines, tileName } from '../shell/homeLines'
import { canPinTop } from '../../../src/admin/pinTop'
import UpdateNotice from '../shell/UpdateNotice.vue'

// A drawer mounts when it first opens (`seen`) and stays mounted from then on, keeping its state. Its code loads once
// home is idle, so that first opening does not wait for it; a load that fails is tried again by the opening.
const drawerCode: (() => Promise<unknown>)[] = []
function lazy<T extends Component>(load: () => Promise<{ default: T }>) {
  const comp = defineAsyncComponent(load)
  // Its own loader too, once the code is in: an unresolved async component draws a frame later, and switching from an
  // open drawer would leave a frame with none (the tiles widen and narrow again). `__asyncLoader` is Vue-internal and
  // keeps a failed load, hence only after `load` succeeded; without it, the drawer just draws a frame later.
  drawerCode.push(() => load().then(() => (comp as { __asyncLoader?: () => Promise<unknown> }).__asyncLoader?.()))
  return comp
}
let preload: number | undefined
onMounted(() => {
  preload = window.requestIdleCallback?.(() => drawerCode.forEach((load) => void load().catch(() => {})))
})
onBeforeUnmount(() => {
  if (preload !== undefined) window.cancelIdleCallback(preload)
})
const AlertsDrawer = lazy(() => import('../../../src/admin/AlertsDrawer.vue'))
const BgmDrawer = lazy(() => import('../../../src/admin/BgmDrawer.vue'))
const ChatDrawer = lazy(() => import('../../../src/admin/ChatDrawer.vue'))
const CheckinDrawer = lazy(() => import('../../../src/admin/CheckinDrawer.vue'))
const CommandsDrawer = lazy(() => import('../../../src/admin/CommandsDrawer.vue'))
const ConnectionsDrawer = lazy(() => import('../../../src/admin/ConnectionsDrawer.vue'))
const CounterDrawer = lazy(() => import('../../../src/admin/CounterDrawer.vue'))
const CreditsDrawer = lazy(() => import('../../../src/admin/CreditsDrawer.vue'))
const ImageSizesDrawer = lazy(() => import('../../../src/admin/ImageSizesDrawer.vue'))
const MixerDrawer = lazy(() => import('../../../src/admin/MixerDrawer.vue'))
const RedemptionDrawer = lazy(() => import('../../../src/admin/RedemptionDrawer.vue'))
const RehearsalDrawer = lazy(() => import('../../../src/admin/RehearsalDrawer.vue'))
const RewardsDrawer = lazy(() => import('../../../src/admin/RewardsDrawer.vue'))
const SceneDrawer = lazy(() => import('../../../src/admin/SceneDrawer.vue'))
const ScreenToolsDrawer = lazy(() => import('../../../src/admin/ScreenToolsDrawer.vue'))
const SongsDrawer = lazy(() => import('../../../src/admin/SongsDrawer.vue'))
const SoundDrawer = lazy(() => import('../../../src/admin/SoundDrawer.vue'))

const { t, te, locale } = useI18n()
const toast = useToast()
const switches = useSwitchValues()
/** The card says by itself whether it shows; only a refused click has to be taken back. */
const coverBreak = (on: boolean) =>
  tileAction(
    (on ? showBreak(breakAgain(live.value.breakCard!)) : hideBreak()).then(
      () => void toast.add(infoToast(t(on ? 'appBar.drawer.covered' : 'appBar.drawer.uncovered'))),
      async (e) => {
        await switches.click('break', on, async () => {})
        throw e
      },
    ),
  )
const playSound = (s: { id: string; label: string }) =>
  tileAction(testSound(s.id).then(() => void toast.add(successToast(t('appBar.drawer.played', { name: s.label })))))
// Set once: the app shell renders the target before any page (absent when a test mounts home alone).
const skipLinks = !!document.getElementById('skip-links')

// Kept on the latest `twitch.status` by the app bar.
const overview = twitchOverview
const modules = ref<Schemas['ModuleState'][]>()
// The app's one list: features turned on elsewhere (the sign-in's permission list, another window) show at once.
const shared = useModules().modules
watch(shared, (list) => list && (modules.value = list))
const loadFailed = ref(false)
const updateRead = ref(false)
const busy = ref(false)
// The chat template's problem, pushed as `template.status`; the last one known stays while the socket reconnects.
const lastTemplate = shallowRef<Schemas['TemplateStatus']>()
const templateError = computed(() => lastTemplate.value?.error ?? null)
const notice = ref<{ text: string; error: boolean }>()
const tilesEl = ref<HTMLElement>()
const topEl = ref<HTMLElement>()
const STAGE_ICONS: Record<Stage, string> = {
  before: 'pi pi-list-check',
  live: 'pi pi-circle-fill stage-live',
  after: 'pi pi-flag',
}
const setTopHeight = () => {
  const el = topEl.value
  if (!el) return
  const pinned = canPinTop()
  el.classList.toggle('pinned', pinned)
  document.documentElement.style.setProperty('--page-top-h', `${pinned ? el.offsetHeight : 0}px`)
}
const topObserver = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(setTopHeight)
// Saved tile order (`null`: never arranged). Only this page changes it, so it is read once with the modules.
// Each stage's saved tile order (`null`: never arranged, its defaults).
const savedTiles = ref<Record<Stage, string[] | null>>({ before: null, live: null, after: null })
const arranging = ref(false)
const arrangeButton = ref<{ $el: HTMLElement }>()
let savingTiles = false
let timer: number | undefined

const drawer = useDrawer()
watch(drawer.current, () => (notice.value = undefined))
const seen = ref(new Set<string>())
watch(drawer.current, (id) => id && seen.value.add(id), { immediate: true })
// Kept here, not in the drawer, so messages keep arriving while it is closed.
const chatLog = shallowRef(EMPTY_LOG)
const { recent, loadRecent, unfulfilled, loadUnfulfilled, checkinToday, loadCheckinToday, sounds, loadSounds, playlists, feed, reloadFeedSoon, credits, loadCredits, reloadCreditsSoon, extras, loadExtras } = useHomeData(
  drawer,
  (e) => drawerFailed(e),
)
const songsChanged = ref(0)
watch(songsChanged, () => loadExtras())
// A song request still to be looked at, and a play that went wrong.
const songReward = computed(() => extras.value.rewards?.find((r) => r.id === extras.value.songRules?.rules.reward_id)?.title)
const needsReview = (item: Schemas['FeedItem']) => item.event.kind === 'redemption' && !!songReward.value && item.event.reward === songReward.value
const FAILED_PLAYS = ['sound_missing', 'off_air', 'declined', 'queue_full']
const failedPlay = (item: Schemas['FeedItem']) => !!item.result && FAILED_PLAYS.includes(item.result.outcome)
// shortcut: a feed item has no id to replay by; upgrade with the Host operation.
const replay = () => toast.add(successToast(t('appBar.feed.replayed')))
const queueOf = (stage: Schemas['Stage']) => live.value.queues?.find((q) => q.stage === stage)
const live = useLiveEvents(WS_RETRY_MS, (msg) => {
  if (msg.type === 'songs.changed' || msg.type === 'snapshot') songsChanged.value++
  if (changesFeed(msg.type)) reloadFeedSoon()
  if (changesCredits(msg.type)) reloadCreditsSoon()
  chatLog.value = applyChat(chatLog.value, msg)
  if (changesRecords(msg)) {
    void loadRecent()
    void loadUnfulfilled()
  }
  if (changesCheckins(msg)) void loadCheckinToday()
})
watch(
  () => live.value.template,
  (t) => {
    if (t) lastTemplate.value = t
  },
)
// Its result may still change (queued, then played): not part of the key.
const feedKeys = computed(() =>
  feed.value.state === 'ready' ? contentKeys(feed.value.items, (f) => JSON.stringify([f.at, f.event, f.viewer, f.simulated])) : [],
)
const formatTime = (iso: string) => new Date(iso).toLocaleTimeString(locale.value, { timeStyle: 'short' })
const broadcasterId = computed(() =>
  overview.value?.status.state === 'signed_in' ? overview.value.status.user_id : undefined,
)
const dock = useDock()

// A docked drawer or chat panel narrows the home, so the tiles reflow (four a row to three). Each one slides there from
// where it was instead of jumping: positions are taken before the change and animated once the grid has resized. The
// tile whose drawer opens or closes keeps its place on screen, since the rows above it grow or shrink.
const reduceMotion = matchMedia('(prefers-reduced-motion: reduce)')
const movable = () => [...(tilesEl.value?.querySelectorAll<HTMLElement>('.tiles > li, .pending-grid > li') ?? [])]
let before: Map<HTMLElement, DOMRect> | undefined
let held: HTMLElement | undefined
let forget: number | undefined
watch([drawer.current, () => dock.open, () => dock.docked], ([id], [was]) => {
  before = new Map(movable().map((el) => [el, el.getBoundingClientRect()]))
  held = id === was ? undefined : movable().find((el) => el.querySelector(`[data-drawer-tile="${id ?? was}"]`))
  // A bottom sheet (up to 900px) resizes nothing: drop the positions rather than animate a later, unrelated move.
  window.clearTimeout(forget)
  forget = window.setTimeout(() => (before = undefined), 500)
})
const slide = new ResizeObserver(() => {
  const from = before
  before = undefined
  if (!from) return
  const place = held && from.get(held)
  if (held?.isConnected && place && place.bottom > 0 && place.top < window.innerHeight)
    window.scrollBy({ top: held.getBoundingClientRect().top - place.top, behavior: 'instant' })
  if (reduceMotion.matches) return
  for (const el of movable()) {
    const was = from.get(el)
    if (!was) continue
    el.getAnimations().forEach((a) => a.cancel())
    const now = el.getBoundingClientRect()
    const [dx, dy] = [was.left - now.left, was.top - now.top]
    if (dx || dy) el.animate([{ translate: `${dx}px ${dy}px` }, { translate: '0 0' }], { duration: 200, easing: 'ease-out' })
  }
})
onMounted(() => tilesEl.value && slide.observe(tilesEl.value))
onBeforeUnmount(() => {
  slide.disconnect()
  window.clearTimeout(forget)
})

const stage = useStage({ live: () => live.value, modules: () => modules.value })
const shownStage = stage.shown
// Setting the stage picks it by hand, so pressing the shown one again changes nothing.
const pickStage = (s: Stage) => {
  if (s !== shownStage.value) shownStage.value = s
}
// The docked chat panel already shows the chat.
const dockedTiles = computed(() => new Set(dock.docked ? ['chat'] : []))
// 待處理 shows only with items.
const hiddenNow = computed(() => new Set([...dockedTiles.value, ...(pending.value.length ? [] : ['pending'])]))
// Which of the small tiles are open into their block; this window only, never saved.
// 還沒處理的兌換 starts open: it is work to do.
const opened = ref(new Set(['fulfill']))
const sizeOf = (tile: Tile) => (tile.id in EXPANDS ? (opened.value.has(tile.id) ? EXPANDS[tile.id] : undefined) : tile.size)
/** Opens a small tile into its block (or closes it) and keeps focus on the same place: the block's 收合, or the tile. */
async function setOpened(id: string, open: boolean) {
  const next = new Set(opened.value)
  if (open) next.add(id)
  else next.delete(id)
  opened.value = next
  await nextTick()
  tilesEl.value?.querySelector<HTMLElement>(`[data-expand="${id}"]`)?.focus()
}
const openBlock = (id: string) => setOpened(id, true)
const closeBlock = (id: string) => setOpened(id, false)
const arranged = computed(() =>
  homeTiles(
    modules.value ?? [],
    arrangedTiles(savedTiles.value[shownStage.value], TILES, stageDefaults(shownStage.value)).filter(
      (t) => !hiddenNow.value.has(t.id),
    ),
  ),
)
// An open block goes above everything, the one opened last on top (`opened` keeps that order); the rest keep theirs.
const tiles = computed(() => {
  const open = [...opened.value].reverse().flatMap((id) => arranged.value.find((tile) => tile.id === id) ?? [])
  return [...open, ...arranged.value.filter((tile) => !open.includes(tile))]
})
// OBS problems: read again whenever OBS's scenes or items change, so a fixed one goes away.
const obsSources = useObsSources()
watch(
  // Scenes, items and the scene on air: not a fader or mute moving.
  () => JSON.stringify([live.value.obsState?.scene, live.value.obsState?.scenes]),
  () => void useObsSources(true),
)
const sceneRules = shallowRef<Schemas['SceneRuleBody'][]>([])
// The modules are loaded before home opens, so this reads right away too; only the latest read's answer shows.
let rulesRead = 0
watch(
  () => modules.value?.some((m) => m.id === 'bgm' && m.enabled),
  async (bgm) => {
    const mine = ++rulesRead
    const rules = bgm ? await api(client.GET('/api/admin/music')).then((m) => m.scene_rules, () => []) : []
    if (mine === rulesRead) sceneRules.value = rules
  },
  { immediate: true },
)
// Song requests waiting for review, read again whenever the live socket says the requests changed.
const songReviews = ref(0)
let reviewsRead = 0
watch(
  () => [modules.value?.some((m) => m.id === 'songs' && m.enabled), songsChanged.value] as const,
  async ([songs]) => {
    const mine = ++reviewsRead
    const n = songs ? await api(client.GET('/api/admin/song-requests')).then((b) => b.reviews.length, () => songReviews.value) : 0
    if (mine === reviewsRead) songReviews.value = n
  },
  { immediate: true },
)
// Check-in redemptions that kept failing, read without opening the drawer (the poll is shared with it).
const checkinOn = computed(() => !!modules.value?.some((m) => m.id === 'checkin' && m.enabled))
const { outbox } = useCheckinOutbox(() => checkinOn.value)
const pending = computed<{ id: string; icon: string; text: string; to?: string; drawer?: string }[]>(() => {
  const off = new Set((modules.value ?? []).filter((m) => !m.enabled).map((m) => m.id))
  const dead = checkinOn.value ? (outbox.value?.dead_letters.length ?? 0) : 0
  const bot = botAccount.value
  return [
    ...(bot === 'expired' ? [{ id: 'bot:expired', icon: 'pi pi-exclamation-triangle', text: t('appBar.pending.botExpired'), to: '/settings/connections' }] : []),
    ...(bot === 'refused' ? [{ id: 'bot:refused', icon: 'pi pi-exclamation-triangle', text: t('appBar.pending.botRefused'), to: '/commands' }] : []),
    ...(dead ? [{ id: 'checkin:dead', icon: 'pi pi-exclamation-triangle', text: t('home.pendingCheckin', { n: dead }), drawer: 'checkin' }] : []),
    ...(songReviews.value ? [{ id: 'songs:review', icon: 'pi pi-inbox', text: t('home.pendingSongs', { n: songReviews.value }), to: '/songs' }] : []),
    ...obsProblems(obsSources.value, sceneRules.value, off, t).map((p) =>
      p.id === 'bgm:scene'
        ? { ...p, icon: 'pi pi-headphones', text: t('appBar.tile.bgmOffAir') }
        : { ...p, icon: 'pi pi-clone', text: p.text.replace(/^「(.+?)」/, '$1 Overlay ') },
    ),
  ]
})

// Shown at once, not throttled: the mixer (the mic's mute), and lines that change rarely or by the streamer's own
// click (scene, break card, track, a counter's +1/−1). Busy counts (alerts, chat) stay throttled, except while numbers
// are masked: whether a tile has one to mask goes by its latest line, so an older one left on it would show its number.
const IMMEDIATE_TILES = new Set(['mixer', 'scene', 'screen-tools', 'bgm', 'counter'])
const lines = computed(() =>
  tileLines(
    {
      live: live.value, unfulfilled: unfulfilled.value, extras: extras.value, mode: modes.active,
      viewers: { total: TOTAL_VIEWERS, today: NEW_VIEWERS_TODAY }, recent: recent.value, checkinToday: checkinToday.value, sounds: sounds.value, playlists: playlists.value, feed: feed.value, credits: credits.value,
      // 開播前 has no stream to count yet: the last one's alerts and messages are not this one's.
      session: shownStage.value === 'before' ? undefined : stage.session.value,
      stats: statsLine(), summary: summaryLine(), mixer: mixerLine(),
    },
    t,
  ),
)





// 下播後 numbers: masked ones show 「––」 (a tile's only when it has a number); 整頁不顯示 folds the tiles behind one
// card, and 「這次看一下」 opens them for this visit only.
type NumbersMode = Schemas['NumbersMode']
const NUMBER_MODES: NumbersMode[] = ['show', 'mask', 'hide']
const numbers = useAfterNumbers()
const peek = ref(false)
watch(shownStage, () => (peek.value = false))
const folded = computed(() => shownStage.value === 'after' && numbers.mode === 'hide' && !peek.value)
const masking = computed(() => shownStage.value === 'after' && numbers.mode === 'mask')
const hasCount = (id: string) => {
  // 本場摘要 has a time in the number's place: how long it ran, which its open block shows as well.
  if (id === 'summary') return false
  const line = lines.value[id]
  // Only a count is a number to mask: a scene, a song or a state (開著, 顯示中) stays, and so does its tile's button.
  return id.startsWith('stats.') || (line?.state === 'ready' && !!line.num && COUNT.test(line.num))
}
const maskableNumber = (id: string) => masking.value && hasCount(id)
const maskedNumber = (id: string) => maskableNumber(id) && isMasked(id)
// Arranging shows the tiles that 整頁不顯示 folds away, not their numbers, nor a line that has some.
const maskedInArrange = (id: string) => maskedNumber(id) || (folded.value && hasCount(id))
const linesInArrange = computed(() =>
  folded.value
    ? Object.fromEntries(Object.entries(lines.value).map(([id, line]) => [id, line.state === 'ready' && /\d/.test(line.text) ? { ...line, text: '' } : line]))
    : lines.value,
)
const saveNumbers = (change: Partial<Schemas['AfterNumbers']>) => tileAction(saveAfterNumbers(change))
/** Shows one masked number, or masks it again. */
const toggleNumber = (id: string) => tileAction(isMasked(id) ? reveal(id) : saveAfterNumbers({ revealed: numbers.revealed.filter((r) => r !== id) }))

/** The waiting count's button in its open block, named as the one on its small tile. */
const waiting = computed(() => (unfulfilled.value.state === 'ready' ? unfulfilled.value.total : 0))
const fulfillToggle = computed(() =>
  maskedNumber('fulfill')
    ? t('app.labelled', { label: t('home.numbers.reveal'), value: moduleName('fulfill') })
    : t('app.labelled', { label: t('home.numbers.mask'), value: `${moduleName('fulfill')} ${t('home.unfulfilledCount', { n: waiting.value })}` }),
)
// The button and the link go once there is no count to mask or to open (none waiting, or the list failed): their focus
// moves on in the block's head.
watch(
  () => [maskableNumber('fulfill'), !!waiting.value] as const,
  () => {
    if (document.activeElement?.matches('#block-fulfill .block-head :is(.count-toggle, a)')) void keepFocus(() => document.querySelector<HTMLElement>('#block-fulfill .block-head button'))
  },
)
// The tabs' badges show the same count, also while the list loads or fails to.
watchEffect(() => (waitingMasked.value = folded.value || (masking.value && isMasked('fulfill'))))
onBeforeUnmount(() => (waitingMasked.value = false))

// A tile's in-place action reports a failure as a toast: its drawer, where notices show, is closed.
const tileAction = (p: Promise<unknown>) =>
  p.catch((e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e))))
// The break card from a tile shows again the way it was last set (minutes or until a time).
const breakAgain = (card: Schemas['BreakPayload']) =>
  card.mode === 'until' ? { until: card.untilTime } : { minutes: card.minutes }

// 音訊混音: the chosen mic only (never guessed); the tile shows OBS's state, so a mute shows once OBS has made it.
const mic = useMic()
const micState = computed(() => {
  const obs = live.value.obsState
  // `short` goes in the tile's value; `reason`, the longer why, is read out for the disabled mute button.
  if (!obsReady(obs)) return { short: t('scene.notConnected'), reason: t('scene.notConnected') }
  if (mic.value === undefined) return {}
  if (!mic.value) return { short: t('mixer.tile.noMicShort'), reason: t('mixer.tile.noMic') }
  const input = obs.inputs.find((i) => i.name === mic.value)
  return input ? { input } : { short: t('mixer.tile.micMissingShort'), reason: t('mixer.micMissing', { input: mic.value }) }
})
const micBusy = ref(false)
async function toggleMic() {
  const input = micState.value.input
  if (!input) return
  micBusy.value = true
  await tileAction(
    api(client.PUT('/api/admin/obs/input', { body: { input: input.name, muted: !input.muted } })).then(() => {
      if (!input.muted) toast.add(warnToast(t('appBar.drawer.micMuted')))
    }),
  )
  micBusy.value = false
  // Greyed while the request ran, which drops the focus to the page: it goes back to the button, unless focus moved on by itself.
  void nextTick(() => {
    const now = document.activeElement as HTMLButtonElement | null
    if (!now || now === document.body || !now.isConnected || now.disabled || now.matches('main h1')) document.getElementById('tile-mute')?.focus()
  })
}
function mixerLine(): Line {
  const { input, short, reason } = micState.value
  // A tile with buttons shows no line (HomeTile), so the state goes in the value, as the prototype has it.
  if (!input) return short ? { state: 'ready', num: short, text: reason } : { state: 'loading' }
  return {
    state: 'ready',
    num: t(input.muted ? 'mixer.tile.muted' : 'mixer.tile.on'),
    unit: input.name,
    // Every source, as the prototype counts them (the app counts those in the scene).
    text: t('appBar.tile.inputs', { n: live.value.obsState!.inputs.length }),
  }
}

const drawerFailed = (e: unknown) =>
  (notice.value = { text: e instanceof ApiError ? errorMessage(e.code) : String(e), error: true })
const attention = computed<Record<string, boolean>>(() => ({
  chat: templateError.value !== null,
  mixer: !!micState.value.input?.muted,
}))

/** The small 本場直播 tile: how long it has run, with redemptions and subs. */
function statsLine(): Line {
  if (stage.failed.value) return { state: 'failed' }
  const s = stage.session.value
  if (!s) return { state: 'ready', text: t(stage.notLive.value ? 'stage.notLive' : shownStage.value === 'live' ? 'stage.waiting' : 'stage.noStream') }
  // 下播後 with numbers masked: its counts too, each until revealed.
  const n = (key: string, v: number) => (shownStage.value === 'after' && isMasked(`stats.${key}`) ? MASKED : v)
  return { state: 'ready', num: stage.when.value, text: t('home.statsLine', { redemptions: n('redemptions', s.redemptions), subs: n('subs', s.subs) }) }
}

/** The small 本場摘要 tile: how long the last stream ran, with its peak; as 本場直播 while none has ended (its block is the same). */
function summaryLine(): Line {
  if (stage.failed.value) return { state: 'failed' }
  const s = stage.session.value
  if (!s?.endedAt) return statsLine()
  const peak = stage.stats.value.find((n) => n.key === 'peak')
  return { state: 'ready', num: clockText(Date.parse(s.endedAt) - Date.parse(s.startedAt)), text: peak ? t('stage.peak', { n: masking.value && isMasked('stats.peak') ? MASKED : peak.value }) : '' }
}



const moduleName = (id: string) => tileName(id, t, te)

// Whether the saved tile order has been read; the modules can arrive first, from another page's read.
let tilesRead = false

async function refresh() {
  if (!tilesRead) {
    const [before, live, after] = await Promise.all(
      STAGES.map((stage) => api(client.GET('/api/admin/home-tiles', { params: { query: { stage } } }))),
    )
    savedTiles.value = { before, live, after }
    tilesRead = true
  }
  // Read into the shared list, so an older answer never replaces a newer one, here or on the tabs.
  await reloadModules()
  modules.value = shared.value ?? modules.value
}

// A modal drawer makes the toasts inert (not clickable, not read out), so results show inside it while it is modal.
function notify(text: string, error: boolean) {
  if (document.querySelector('.drawer-dialog[open]')) notice.value = { text, error }
  else toast.add(error ? errorToast(text) : successToast(text))
}

// Tiles and lights are disclosure buttons: a second press closes their drawer.
const toggle = (id: string, el: EventTarget | null) =>
  drawer.current.value === id ? drawer.close() : drawer.open(id, el)

async function run(action: () => Promise<unknown>) {
  busy.value = true
  notice.value = undefined
  try {
    await action()
    await refresh()
  } catch (e) {
    loadFailed.value = !modules.value
    notify(e instanceof ApiError ? errorMessage(e.code) : String(e), true)
  } finally {
    busy.value = false
  }
}

provide(HOME_DRAWER, { notice, busy, run, notify, failed: drawerFailed })


// The section itself shows no focus ring, so it only takes focus while it has nothing focusable (loading, failed).
const firstTile = () =>
  tilesEl.value?.querySelector<HTMLElement>('[data-drawer-tile], [data-expand], [data-drawer-arrange]') ?? tilesEl.value
const focusTiles = () => firstTile()?.focus()

/** Closes an open drawer first (submitting its changes); a failed submit keeps the drawer and the normal home. */
async function enterArrange() {
  if (!(await drawer.close())) return
  arranging.value = true
  await nextTick()
  tilesEl.value?.querySelector<HTMLElement>('[data-arrange-done]')?.focus()
}

async function leaveArrange() {
  arranging.value = false
  await nextTick()
  arrangeButton.value?.$el.focus()
}

/**
 * Shows the tile order `next` at once and saves it; a failure puts the previous order back and reports it, even
 * after arrange mode was left. Returns nothing while another save runs, so saves never overlap.
 */
function saveTiles(next: string[] | null): Promise<boolean> | undefined {
  if (savingTiles) return
  savingTiles = true
  // The stage being edited now; a failure puts back that stage's order even if another is shown by then.
  const stage = shownStage.value
  const previous = savedTiles.value[stage]
  savedTiles.value = { ...savedTiles.value, [stage]: next }
  return api(client.PUT('/api/admin/home-tiles', { params: { query: { stage } }, body: next }))
    .then(
      () => true,
      (e) => {
        savedTiles.value = { ...savedTiles.value, [stage]: previous }
        notify(e instanceof ApiError ? errorMessage(e.code) : String(e), true)
        return false
      },
    )
    .finally(() => (savingTiles = false))
}

// Esc leaves arrange mode, but an open drawer or dialog (the close hint) takes it first. Listens in the capture
// phase: browsers run microtasks between listeners, so the drawer's own Esc listener may have finished closing it
// before a bubbling listener here would run.
function onKeydown(e: KeyboardEvent) {
  if (e.key !== 'Escape' || e.defaultPrevented || !arranging.value) return
  if (!drawer.current.value && !document.querySelector('dialog[open]')) leaveArrange()
}

onMounted(async () => {
  setTopHeight()
  if (topEl.value) topObserver?.observe(topEl.value)
  addEventListener('resize', setTopHeight)
  document.addEventListener('keydown', onKeydown, true)
  // Statuses are pushed. Until the first full load succeeds, retry it, so one startup failure does not leave the
  // tiles empty. Started before any await: leaving the page before the first load ends must still stop it.
  timer = window.setInterval(() => {
    if (tilesRead && modules.value) window.clearInterval(timer)
    else refresh().catch(() => {})
  }, 2000)
  await run(async () => {})
  void loadSounds()
  void loadCredits()
  loadExtras()
  // The opener is a tile: wait until the tiles are drawn.
  await new Promise<void>((done) => watch(updateRead, (read) => read && done(), { immediate: true }))
  await focusReturnTarget()
})
onBeforeUnmount(() => {
  topObserver?.disconnect()
  removeEventListener('resize', setTopHeight)
  document.documentElement.style.removeProperty('--page-top-h')
  window.clearInterval(timer)
  document.removeEventListener('keydown', onKeydown, true)
})
</script>

<style scoped>
.feed-list li {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem 0.75rem;
  padding: 0.25rem 0;
}

.feed-text {
  flex: 1 1 12rem;
  min-width: 0;
  overflow-wrap: anywhere;
}

.pf-pick {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
}

.review {
  margin-inline-start: 0.25rem;
  color: var(--p-primary-color);
}

.feed-result {
  color: var(--p-text-muted-color);
}

.feed-text .tag {
  margin-inline-start: 0.5rem;
  padding: 0 0.5rem;
  border-radius: 999px;
  font-size: 0.85em;
  background: var(--p-content-hover-background);
}

.folded {
  display: grid;
  justify-items: start;
  gap: 0.75rem;
}

.folded p {
  margin: 0;
}

.tile-switch {
  font-size: 0.8125rem;
  color: var(--p-text-muted-color);
}

.top {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem 1rem;
  margin-bottom: 0.75rem;
}

/* Same sticky rule as FullPage.vue (canPinTop): pinned under the app bar while the window is wide and tall enough. */
.top.pinned {
  position: sticky;
  top: var(--appbar-h, 0px);
  z-index: 2;
  margin-top: -0.5rem;
  margin-bottom: 0;
  padding: 0.5rem 0 0.75rem;
  background: var(--p-surface-950);
}

.stage-switch {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  min-width: 0;
  max-width: 100%;
}

/* Narrow: the three stages stay on one row and scroll sideways when they do not fit. */
.stage-tabs {
  max-width: 100%;
  overflow: auto hidden;
  scrollbar-width: none;
}

.stage-tabs > button {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
}

/* A large text size on a phone: each stage's icon goes over its name, so the three still fit. */
@container view (max-width: 16rem) {
  .stage-tabs {
    flex-wrap: wrap;
  }

  .stage-tabs > button {
    flex-direction: column;
    gap: 0.125rem;
    padding-inline: 0.25rem;
  }
}

@media (max-width: 360px) {
  .stage-tabs > button {
    padding-inline: 0.5rem;
  }
}

.stage-tabs > button:focus-visible {
  outline-offset: -2px;
}

.stage-tabs > button[aria-pressed='true'] {
  border-bottom-color: var(--p-primary-color);
  color: var(--p-primary-color);
  font-weight: 600;
}

/* A short window: a slimmer stage row, so the tiles start higher. */
@media (min-width: 601px) and (min-height: 560px) and (max-height: 800px) {
  .top.pinned {
    padding-block: 0.25rem 0.5rem;
  }

  .top :deep(.p-button),
  .stage-tabs > button {
    padding-block: 0.3125rem;
  }

  /* A segmented choice pads its content, not the button. */
  .stage-switch :deep(.p-togglebutton-content) {
    padding-block: 0.3125rem;
  }
}

.stage-tabs .stage-live {
  color: var(--p-red-400);
  font-size: 0.5rem;
}

.lights {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.plain {
  list-style: none;
  padding: 0;
}

/* Things to fix (prototype `.wg-attn`): a tinted button each, as many a row as fit. */
.pending-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(18rem, 100%), 1fr));
  grid-auto-rows: 1fr;
  gap: 0.5rem;
  margin: 0;
}

.pending-item {
  box-sizing: border-box;
  display: flex;
  align-items: center;
  gap: 0.75rem;
  width: 100%;
  height: 100%;
  padding: 0.75rem 1rem;
  border: 0;
  border-radius: 6px;
  background: color-mix(in srgb, var(--p-yellow-400) 14%, var(--p-surface-900));
  color: inherit;
  font: inherit;
  text-align: start;
  text-decoration: none;
  cursor: pointer;
}

.pending-item:hover {
  background: color-mix(in srgb, var(--p-yellow-400) 22%, var(--p-surface-900));
}

.pending-item > .pi:first-child {
  color: var(--p-yellow-400);
}

/* Waiting for review is no problem: the old prototype tints it with the primary colour. */
.pending-item.info {
  background: color-mix(in srgb, var(--p-primary-color) 18%, var(--p-surface-900));
}

.pending-item.info > .pi:first-child {
  color: var(--p-primary-color);
}

.pending-item > span {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.tag {
  font-size: 0.8125rem;
  color: var(--p-primary-color);
}

.grid {
  display: grid;
  /* 12.5rem = 200px at the default font size. */
  grid-template-columns: repeat(auto-fill, minmax(min(12.5rem, 100%), 1fr));
  gap: 0.75rem;
}

/* The prototype's 12-column home: a tile takes 3 columns, `size-m` 4, `size-w` the whole row. Tiles in one row
   share its height (each tile fills its cell), so their edges line up. */
.tiles {
  display: grid;
  /* A small tile before a full-row block leaves room beside it: the next small ones fill it, and Tab and screen readers
     follow what is seen. */
  grid-auto-flow: dense;
  reading-flow: grid-rows;
  grid-template-columns: repeat(12, minmax(0, 1fr));
  gap: 0.75rem;
}

.tiles > li {
  grid-column: span 3;
  min-width: 0;
}

.tiles > li.size-m {
  grid-column: span 4;
}

.tiles > li.size-l {
  grid-column: span 8;
}

.tiles > li.size-w {
  grid-column: 1 / -1;
}

/* Three small tiles a row, then two: by the home's own width, so an open drawer or chat panel reflows them too. */
@container view (max-width: 60rem) {
  .tiles > li {
    grid-column: span 4;
  }

  .tiles > li.size-m {
    grid-column: span 6;
  }

  .tiles > li.size-l {
    grid-column: 1 / -1;
  }
}

@container view (max-width: 40rem) {
  .tiles > li {
    grid-column: span 6;
  }

  .tiles > li.size-m {
    grid-column: 1 / -1;
  }
}

/* A large text size on a phone (rem grows with it): half the row leaves a name a character or two, so one a row.
   17rem stays under the 17.5rem a 320px phone has at 100%. */
@container view (max-width: 17rem) {
  .tiles > li {
    grid-column: 1 / -1;
  }
}

.block-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
}

/* A narrow head breaks its title, never the count or the link beside it. */
.block-head :is(a, .count-toggle) {
  white-space: nowrap;
}

/* The waiting count while numbers are masked: it shows the number, and masks it again. */
.count-toggle {
  min-height: 24px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--p-text-muted-color);
  font: inherit;
  cursor: pointer;
}

.count-toggle:hover {
  color: var(--p-text-color);
}

/* QueueArea's root takes this page's scoped styles, so a queue block on the grid would get the same card. */
.block,
.tiles .queue {
  padding: 1rem 1.125rem;
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.block h2 {
  margin: 0;
}

@container view (max-width: 36rem) {
  .grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
}

#tiles:focus {
  outline: none;
}

/* Wider than 900px the drawer is an aside beside the page, however narrow that leaves the tiles: floating over them, it
   kept the ones under it out of reach. */
.layout {
  display: flex;
  align-items: flex-start;
  /* The drawer and the tiles slide in from outside the page: no sideways scrollbar meanwhile (`clip` keeps sticky). */
  overflow-x: clip;
}

.layout > main {
  flex: 1;
  min-width: 0;
}

.stage-switch .manual {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
