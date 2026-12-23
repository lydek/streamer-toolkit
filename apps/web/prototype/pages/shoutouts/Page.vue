<template>
  <!-- SO: the clip queue played on `/overlay/clip/`. Durations and states are the Host's estimates. -->
  <FullPage overlay="clip" :status="t('shoutouts.summary')">
    <div class="shoutouts">
      <!-- Focus is caught on the way down, before the box lists the suggestions, so they are read again first. -->
      <form class="add" data-shoutout @submit.prevent="sendShoutout" @focus.capture="readAgain">
        <!-- Suggestions: this stream's raiders not shouted out yet, then channels shouted out before. Picking one fills
             in its login only; 推薦 still sends. Names are Twitch text: text interpolation only. -->
        <AutoComplete
          v-model="channel" v-filled
          :suggestions="shown"
          option-group-label="label"
          option-group-children="items"
          complete-on-focus
          :show-empty-message="false"
          fluid
          :placeholder="t('shoutouts.soHint')"
          :aria-label="t('shoutouts.soChannel')"
          @complete="suggest($event.query)"
        >
          <template #optiongroup="{ option }">{{ option.label }}</template>
          <template #option="{ option }">
            <span class="suggestion">
              <span>{{ known.get(option)?.name ?? option }}</span>
              <span v-if="known.get(option)?.name.toLowerCase() !== option" class="muted">{{ option }}</span>
              <span class="muted">{{ known.get(option)?.note }}</span>
            </span>
          </template>
        </AutoComplete>
        <Button type="submit" :label="noScope ? t('shoutouts.clipOnly') : t('shoutouts.send')" :disabled="sending" />
      </form>
      <p v-if="noScope" class="scope-hint" data-no-scope>
        {{ t('shoutouts.noScope') }}
        <Button :label="t('shoutouts.grant')" text size="small" @click="grant" />
      </p>
      <form class="add" data-add-clip @submit.prevent="add">
        <InputText v-model="input" v-filled :placeholder="t('shoutouts.inputHint')" :aria-label="t('shoutouts.input')" />
        <Button type="submit" :label="t('shoutouts.add')" :disabled="busy" />
      </form>

      <!-- A failed reload keeps what was loaded, so the controls stay. -->
      <LoadFailed v-if="failed" :message="failed" @retry="load" />
      <p v-else-if="!clips">{{ t('app.loading') }}</p>
      <section v-if="clips" class="tbl-wrap now" aria-labelledby="so-player">
        <h3 id="so-player" class="sr-only">{{ t('shoutouts.player') }}</h3>
        <div class="player">
          <span class="cover tint-blue" aria-hidden="true"><i class="pi pi-video"></i></span>
          <!-- Clip titles and channel names are Twitch text: text interpolation only. -->
          <div class="playing">
            <b v-if="clips.current">{{ clips.current.title }}</b>
            <span class="muted" data-clip-state>{{ stateLine }}</span>
            <Tag v-if="clips.current?.labels.length" :value="t('shoutouts.labeledHint')" severity="warn" class="hint" />
            <Tag v-if="clips.held" :value="t('shoutouts.modePaused')" severity="secondary" class="hint" />
          </div>
          <div class="controls">
            <Button v-for="c in controls" :key="c.command" :icon="c.icon" text severity="secondary" :aria-label="c.label" :title="c.label" :disabled="c.disabled" @click="command(c.command)" />
          </div>
        </div>
      </section>

      <!-- The queue, this stream's shout-outs and the settings are not used at once: one at a time. -->
      <Tabs v-model:value="section" class="page-sections">
        <TabList>
          <Tab value="queue">{{ t('shoutouts.queueHeading') }} <span v-if="clips" class="count">{{ clips.queue.length }}</span></Tab>
          <Tab value="history">{{ t('shoutouts.history') }}</Tab>
          <Tab value="settings">{{ t('shoutouts.settings') }}</Tab>
        </TabList>
        <TabPanels>
        <TabPanel value="queue">
          <section v-if="clips" aria-labelledby="so-queue">
            <ShownList more :items="queued" head-class="sec-head" :label="t('shoutouts.searchQueue')" :text="(c) => `${c.title} ${c.broadcasterName}`">
            <template #head>
              <h3 id="so-queue" class="sr-only">{{ t('shoutouts.queueHeading') }} <span class="count">{{ clips.queue.length }}</span></h3>
            </template>
            <template v-if="clips.queue.length" #action>
              <Button :label="t('shoutouts.clear')" text size="small" @click="clear" />
            </template>
            <template #default="{ items }">
            <div class="tbl-wrap">
            <table v-if="queued.length" class="fixed-cols queue-cols two-up table">
              <thead>
                <tr>
                  <th scope="col">{{ t('shoutouts.clip') }}</th>
                  <th scope="col">{{ t('shoutouts.channel') }}</th>
                  <th scope="col">{{ t('shoutouts.length') }}</th>
                  <th scope="col"><span class="sr-only">{{ t('shoutouts.remove') }}</span></th>
                </tr>
              </thead>
              <tbody v-on="onQueue">
                <tr v-for="c in items" :key="c.entry">
                  <td class="text" :data-label="t('shoutouts.clip')">{{ c.title }} <Tag v-if="c.labels.length" :value="t('shoutouts.labeledHint')" severity="secondary" /></td>
                  <td class="text" :data-label="t('shoutouts.channel')">{{ c.broadcasterName }}</td>
                  <td :data-label="t('shoutouts.length')">{{ t('shoutouts.secondsOf', { s: seconds(c.durationMs) }) }}</td>
                  <td class="cell-end">
                    <Button :label="t('shoutouts.remove')" text size="small" data-remove-clip :aria-label="t('shoutouts.removeOf', { clip: c.title })" @click="removeClip($event, c.entry)" />
                  </td>
                </tr>
              </tbody>
            </table>
            <div v-else class="empty"><i class="pi pi-video" aria-hidden="true"></i><b>{{ t('shoutouts.emptyQueue') }}</b></div>
            </div>
            </template>
            </ShownList>
          </section>
        </TabPanel>
        <TabPanel value="history">
          <section aria-labelledby="so-history">
            <ShownList :items="past" head-class="sec-head" :label="t('shoutouts.searchHistory')" :text="(s) => `${s.channelName} ${s.clip?.title ?? ''}`">
            <template #head><h3 id="so-history" class="sr-only">{{ t('shoutouts.history') }}</h3></template>
            <template #default="{ items }">
            <div class="tbl-wrap">
            <!-- Channel names and clip titles are Twitch text: text interpolation only. -->
            <table v-if="past.length" class="fixed-cols history-cols two-up table">
              <thead>
                <tr>
                  <th scope="col">{{ t('shoutouts.time') }}</th>
                  <th scope="col">{{ t('shoutouts.channel') }}</th>
                  <th scope="col">{{ t('shoutouts.clip') }}</th>
                  <th scope="col"><span class="sr-only">{{ t('shoutouts.replayClip') }}</span></th>
                </tr>
              </thead>
              <tbody v-on="onHistory">
                <tr v-for="s in items" :key="s.id">
                  <td :data-label="t('shoutouts.time')">{{ formatClock(s.at) }}</td>
                  <td class="text" :data-label="t('shoutouts.channel')">
                    <b>{{ s.channelName }}</b>
                    <Tag v-if="s.raid" :value="t('shoutouts.raidTag')" severity="secondary" />
                    <Tag v-if="s.shoutoutError" :value="t('shoutouts.notSent')" severity="warn" />
                  </td>
                  <td class="text" :data-label="t('shoutouts.clip')">{{ s.clip ? `${s.clip.title} · ${duration(s.clip.durationMs)}` : t(s.shoutoutError ? 'shoutouts.noClipAtAll' : 'shoutouts.noClip') }}</td>
                  <td class="cell-end">
                    <Button
                      v-if="s.clip"
                      :label="t('shoutouts.replayClip')"
                      text
                      size="small"
                      :aria-label="t('shoutouts.replayOf', { channel: s.channelName })"
                      @click="replayShoutout(s.id)"
                    />
                  </td>
                </tr>
              </tbody>
            </table>
            <div v-else-if="historyLoaded" class="empty"><i class="pi pi-history" aria-hidden="true"></i><b>{{ t('shoutouts.emptyHistory') }}</b></div>
            </div>
            </template>
            </ShownList>
          </section>
        </TabPanel>
        <TabPanel value="settings">
          <FormPanel v-if="loaded">
            <FormRow :label="t('shoutouts.buffer')" input-id="so-buffer" end>
              <span class="unit-field">
                <InputNumber v-model="buffer" input-id="so-buffer" :aria-label="t('shoutouts.bufferSecs')" :min="0" :max="limits.clips.bufferMax" :max-fraction-digits="0" :allow-empty="false" :use-grouping="false" @update:model-value="commitBuffer" />
                <span>{{ t('shoutouts.seconds') }}</span>
              </span>
            </FormRow>
            <FormRow :label="t('shoutouts.skipLabeled')" label-id="so-skip-labeled" end>
              <ToggleSwitch
                v-model="skipLabeled"
                aria-labelledby="so-skip-labeled"
                :pt="{ input: { 'aria-describedby': 'so-skip-labeled-hint' } }"
                @update:model-value="commitSkipLabeled"
              />
              <template #hint><span id="so-skip-labeled-hint">{{ t('shoutouts.skipLabeledHint') }}</span></template>
            </FormRow>
            <FormRow :label="t('shoutouts.autoOnRaid')" label-id="so-auto-raid" end>
              <ToggleSwitch v-model="autoOnRaid" aria-labelledby="so-auto-raid" @update:model-value="commitAutoOnRaid" />
            </FormRow>
            <FormRow :label="t('shoutouts.maxClipSecs')" input-id="so-max-secs" end>
              <span class="unit-field">
                <InputNumber
                  v-model="maxClipSecs"
                  input-id="so-max-secs"
                  :aria-label="t('shoutouts.maxClipSecsLabel')"
                  :min="limits.clips.secondsMin"
                  :max="limits.clips.secondsMax"
                  :max-fraction-digits="0"
                  :allow-empty="false"
                  :use-grouping="false"
                  @update:model-value="commitMaxClipSecs"
                />
                <span>{{ t('shoutouts.seconds') }}</span>
              </span>
            </FormRow>
            <FormRow :label="t('shoutouts.clipDays')" input-id="so-days" end>
              <span class="unit-field">
                <InputNumber v-model="clipDays" input-id="so-days" :aria-label="t('shoutouts.clipDaysLabel')" :min="limits.clips.daysMin" :max="limits.clips.daysMax" :max-fraction-digits="0" :allow-empty="false" :use-grouping="false" @update:model-value="commitClipDays" />
                <span>{{ t('shoutouts.days') }}</span>
              </span>
            </FormRow>
            <p class="muted commands" data-commands>
              {{ t('shoutouts.commands') }}<code>!so {{ t('shoutouts.account') }}</code>、<code>!replay</code>
            </p>
          </FormPanel>
        </TabPanel>
        </TabPanels>
      </Tabs>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import AutoComplete from 'openvue/autocomplete'
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Tab from 'openvue/tab'
import TabList from 'openvue/tablist'
import TabPanel from 'openvue/tabpanel'
import TabPanels from 'openvue/tabpanels'
import Tabs from 'openvue/tabs'
import Tag from 'openvue/tag'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import ShownList from '../shell/ShownList.vue'
import { useRouter } from 'vue-router'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import { settingQueue, useDrawerSetting } from '../../../src/admin/drawer'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { keepFocus } from '../../../src/admin/page'
import { twitchOverview } from '../../../src/admin/status'
import { useLiveEvents } from '../../../src/admin/liveState'
import { useSteadyRows } from '../../../src/admin/steadyRows'
import { requestScopes } from '../../../src/admin/scopes'
import { vFilled } from '../../../src/admin/validity'
import { formatClock } from '../../../src/format'
import { formatMinSec } from '../../../src/clock'
import { SCOPES } from '../../../src/admin/twitch'
import { WS_RETRY_MS } from '../../../src/overlay/socket'
import limits from '../../../src/api/limits.json'
import { latestOnly } from '../../../src/admin/latest'

type Command = 'play' | 'replay' | 'skip'

const { t } = useI18n()
const section = ref<string | number>('queue')
const toast = useToast()
const clips = ref<Schemas['ClipQueue']>()
// The queue moves up as clips play and the history grows at the top: both wait while their list is in use.
const { rows: queued, drop: dropClip, on: onQueue } = useSteadyRows(() => clips.value?.queue ?? [], (c) => c.entry)
const failed = ref('')
const input = ref('')
const busy = ref(false)
// The remaining time counts down locally from the last load.
const loadedAt = ref(0)
const now = ref(Date.now())
const ticker = setInterval(() => (now.value = Date.now()), 1000)
onBeforeUnmount(() => clearInterval(ticker))

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const seconds = (ms: number) => Math.round(ms / 1000)
const duration = (ms: number) => formatMinSec(seconds(ms))
const active = computed(() => !!clips.value && !['idle', 'stopped'].includes(clips.value.state))
// 模式 paused the clips: play ends that, whatever is queued.
const held = computed(() => !!clips.value?.held)
const canPlay = computed(() => held.value || (!!clips.value && !active.value && clips.value.queue.length > 0))
// The player's three icon buttons; the label is their accessible name and tooltip.
const controls = computed(() => {
  const session = !!clips.value?.sessionId
  return (
    [
      ['play', 'pi pi-play', !canPlay.value],
      ['replay', 'pi pi-replay', !session],
      ['skip', 'pi pi-step-forward', !active.value || !session],
    ] as const
  ).map(([command, icon, disabled]) => ({ command, icon, disabled, label: t(`shoutouts.${command}`) }))
})
const remaining = computed(() => {
  const c = clips.value
  if (!c?.current || c.elapsedMs == null) return null
  return Math.max(0, Math.ceil((c.current.durationMs - c.elapsedMs - Math.max(0, now.value - loadedAt.value)) / 1000))
})
const stateLine = computed(() => {
  const c = clips.value!
  return [
    c.current?.broadcasterName,
    c.held ? undefined : t(`shoutouts.state.${c.state}`),
    remaining.value === null ? undefined : t('shoutouts.remaining', { s: remaining.value }),
  ]
    .filter(Boolean)
    .join(' · ')
})

// Only the newest load writes, so a slow earlier answer cannot put an old state back.
let latest = 0
async function load() {
  const mine = ++latest
  try {
    const next = await api(client.GET('/api/admin/clips'))
    if (mine !== latest) return
    clips.value = next
    loadedAt.value = now.value = Date.now()
    failed.value = ''
  } catch {
    if (mine === latest) failed.value = t('shoutouts.loadFailed')
  }
}

/** Runs a change, says why it failed, and loads what the Host holds now. */
async function change(run: () => Promise<unknown>) {
  try {
    await run()
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
  await load()
}

async function add() {
  // The box stays enabled (disabling it drops keyboard focus), so a second Enter is ignored here.
  if (busy.value) return
  busy.value = true
  await change(async () => {
    await api(client.POST('/api/admin/clips', { body: { input: input.value.trim() } }))
    input.value = ''
    toast.add(successToast(t('shoutouts.added')))
  })
  busy.value = false
}
// 推薦: the Twitch shoutout and the channel's clip; Twitch refusing the shoutout still plays the clip.
const router = useRouter()
const channel = ref('')
const sending = ref(false)
const history = ref<Schemas['ShoutoutInfo'][]>([])
const { rows: past, on: onHistory } = useSteadyRows(() => history.value, (s) => s.id)
const historyLoaded = ref(false)
const noScope = computed(() => twitchOverview.value?.status.state === 'signed_in' && !twitchOverview.value.scopes?.includes(SCOPES.shoutouts))
const grant = () => requestScopes([SCOPES.shoutouts], router).catch((e) => toast.add(errorToast(message(e))))

const suggestions = ref<Schemas['ShoutoutSuggestions']>()
/** Each suggested login's name and what is known of it, for the dropdown. */
const known = computed(
  () =>
    new Map([
      ...(suggestions.value?.past ?? []).map((c) => [c.login, { name: c.name, note: t('shoutouts.soCount', { n: c.count }) }] as const),
      ...(suggestions.value?.raiders ?? []).map((c) => [c.login, { name: c.name, note: t('shoutouts.raidViewers', { n: c.viewers }) }] as const),
    ]),
)
const shown = ref<{ label: string; items: string[] }[]>([])

/** The read the next queries share; dropped when the box gets focus or a shoutout goes out, so the next one reads again. */
let reading: Promise<Schemas['ShoutoutSuggestions'] | undefined> | undefined
let latestQuery = 0
const readAgain = () => (reading = undefined)

/** Lists the suggestions matching `query` by login or name; only the latest query's answer is shown. */
async function suggest(query: string) {
  const n = ++latestQuery
  reading ??= api(client.GET('/api/admin/shoutouts/suggestions')).catch((e) => {
    toast.add(errorToast(message(e)))
    return undefined
  })
  const read = await reading
  if (n !== latestQuery) return
  if (read) suggestions.value = read
  const q = query.trim().replace(/^@/, '').toLowerCase()
  const hit = (c: { login: string; name: string }) => !q || c.login.toLowerCase().includes(q) || c.name.toLowerCase().includes(q)
  const s = suggestions.value
  shown.value = [
    { label: t('shoutouts.suggestRaiders'), items: (s?.raiders ?? []).filter(hit).map((c) => c.login) },
    { label: t('shoutouts.suggestPast'), items: (s?.past ?? []).filter(hit).map((c) => c.login) },
  ].filter((g) => g.items.length)
}

const loadHistory = latestOnly(
  () => api(client.GET('/api/admin/shoutouts')),
  (list) => {
    history.value = list
    historyLoaded.value = true
  },
  (e) => toast.add(errorToast(message(e))),
)

async function sendShoutout() {
  if (sending.value) return
  sending.value = true
  await change(async () => {
    const { shoutout, clipError, notRecorded } = await api(client.POST('/api/admin/shoutouts', { body: { channel: channel.value.trim() } }))
    if (notRecorded) toast.add(errorToast(t('shoutouts.notRecorded')))
    channel.value = ''
    if (shoutout.shoutoutError) toast.add(errorToast(t('shoutouts.notSentReason', { reason: errorMessage(shoutout.shoutoutError) })))
    if (clipError) toast.add(errorToast(t('shoutouts.noClipReason', { reason: errorMessage(clipError) })))
    if (!shoutout.shoutoutError) toast.add(successToast(t(shoutout.clip ? 'shoutouts.sentClip' : 'shoutouts.sent')))
    else if (shoutout.clip) toast.add(successToast(t('shoutouts.clipQueued')))
  })
  await loadHistory()
  // A raider shouted out moves down.
  readAgain()
  sending.value = false
}
const replayShoutout = (id: string) => change(() => api(client.POST('/api/admin/shoutouts/{id}/replay', { params: { path: { id } } })))

// The button pressed goes with its row (or with the whole queue): focus moves to the next row's 移除, else the last one,
// else the box that adds a clip.
const clipBox = () => document.querySelector<HTMLElement>('[data-add-clip] input')
async function removeClip(e: Event, entry: string) {
  const at = [...document.querySelectorAll('[data-remove-clip]')].indexOf(e.currentTarget as Element)
  dropClip(entry)
  await change(() => api(client.DELETE('/api/admin/clips/{entry}', { params: { path: { entry } } })))
  await keepFocus(() => {
    const left = document.querySelectorAll<HTMLElement>('[data-remove-clip]')
    return left[Math.min(at, left.length - 1)] ?? clipBox()
  })
}
async function clear() {
  await change(() => api(client.DELETE('/api/admin/clips')))
  await keepFocus(clipBox)
}
function command(name: Command) {
  const sessionId = clips.value?.sessionId ?? ''
  return change(() => {
    if (name === 'skip' || name === 'replay') return api(client.POST(`/api/admin/clips/${name}`, { body: { sessionId } }))
    return api(client.POST(`/api/admin/clips/${name}`))
  })
}

// The settings as saved. PUT takes them all, so each save sends the other one as it is now; leaving the page waits
// for a save still running and stays when it fails.
const loaded = ref(false)
const savedBuffer = ref(0)
const savedSkipLabeled = ref(true)
const save = (patch: Partial<Schemas['ClipSettings']>) =>
  api(client.PUT('/api/admin/clips/settings', { body: { bufferSecs: savedBuffer.value, skipLabeled: savedSkipLabeled.value, ...patch } }))
const queue = settingQueue()
const { value: buffer, commit: commitBuffer } = useDrawerSetting(savedBuffer, (bufferSecs) => save({ bufferSecs }), queue)
const { value: skipLabeled, commit: commitSkipLabeled } = useDrawerSetting(savedSkipLabeled, (v) => save({ skipLabeled: v }), queue)
const savedMaxClipSecs = ref(60)
const savedClipDays = ref(90)
const savedAutoOnRaid = ref(false)
const saveShoutout = (patch: Partial<Schemas['ShoutoutSettings']>) =>
  api(
    client.PUT('/api/admin/shoutouts/settings', {
      body: { maxClipSecs: savedMaxClipSecs.value, clipDays: savedClipDays.value, autoOnRaid: savedAutoOnRaid.value, ...patch },
    }),
  )
const { value: maxClipSecs, commit: commitMaxClipSecs } = useDrawerSetting(savedMaxClipSecs, (v) => saveShoutout({ maxClipSecs: v }), queue)
const { value: clipDays, commit: commitClipDays } = useDrawerSetting(savedClipDays, (v) => saveShoutout({ clipDays: v }), queue)
const { value: autoOnRaid, commit: commitAutoOnRaid } = useDrawerSetting(savedAutoOnRaid, (v) => saveShoutout({ autoOnRaid: v }), queue)

async function loadSettings() {
  try {
    const [s, so] = await Promise.all([api(client.GET('/api/admin/clips/settings')), api(client.GET('/api/admin/shoutouts/settings'))])
    savedMaxClipSecs.value = so.maxClipSecs
    savedClipDays.value = so.clipDays
    savedAutoOnRaid.value = so.autoOnRaid
    savedBuffer.value = s.bufferSecs
    savedSkipLabeled.value = s.skipLabeled
    loaded.value = true
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

// The player moves on by itself: every `clip.state` event (and a reconnect's snapshot) reloads the queue.
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (msg.type === 'clip.state' || msg.type === 'snapshot') {
    void load()
    void loadHistory()
  }
  // A kept shoutout (with or without a clip, from chat or a raid too) and a new stream change this stream's SO.
  if (msg.type === 'clips.shoutouts' || msg.type === 'stream.status') void loadHistory()
  // A reconnect also retries settings that never loaded.
  if (msg.type === 'snapshot' && !loaded.value) void loadSettings()
})
void load()
void loadSettings()
void loadHistory()
</script>

<style scoped>
.shoutouts {
  display: grid;
  gap: 1rem;
  max-width: 72rem;
}

.shoutouts .tbl-wrap {
  margin-top: 0;
}

.add {
  display: flex;
  /* The app stacks every form; these two are one line. */
  flex-direction: row;
  gap: 0.5rem;
  max-width: 40rem;
  padding: 0.875rem;
  border: 1px dashed var(--p-surface-600);
  border-radius: 6px;
}

.add > :first-child {
  flex: 1;
  max-width: 20rem;
}

.suggestion {
  display: flex;
  flex-wrap: wrap;
  gap: 0 0.5rem;
}

.player {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 1rem;
  align-items: center;
  padding: 1rem;
}

.cover {
  display: grid;
  place-items: center;
  width: 4.5rem;
  height: 4.5rem;
  border-radius: 6px;
  font-size: 1.75rem;
}

.playing {
  display: grid;
  gap: 0.25rem;
  overflow-wrap: anywhere;
}

.controls {
  display: flex;
  grid-column: 1 / -1;
  gap: 0.25rem;
}

/* Twitch titles and names can be one long word: it must wrap, or the card clips the row's button. */
.page-sections .text {
  overflow-wrap: anywhere;
}

/* The short cells and the row's button keep their one line; the long ones give way. */
.page-sections .table :is(th, td:not(.text)),
.page-sections .table :deep(.p-button-label) {
  white-space: nowrap;
}

@container view (max-width: 30rem) {
  .cover {
    width: 3rem;
    height: 3rem;
    font-size: 1.25rem;
  }

}

.hint {
  justify-self: start;
}

.commands {
  margin: 0;
  padding: 0.5rem 0 0.75rem;
}

/* Narrow rows: values start at the top and a tag keeps its own width. */
.table tbody tr {
  align-items: start;
}

.table td :deep(.p-tag) {
  justify-self: start;
}

.scope-hint {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  margin: 0;
}

.muted {
  color: var(--p-text-muted-color);
}

.cell-end {
  text-align: end;
}

/* Phones: a number sits under its label, as the old file. */
@media (max-width: 600px) {
  :deep(.form-row.end:has(.unit-field)) {
    grid-template-columns: minmax(0, 1fr);
  }

  :deep(.form-row.end:has(.unit-field) .field) {
    justify-self: start;
  }
}

/* 佇列 and 本場推薦: the heading sits above its card, as the old file. */
.sec-head {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
}

.sec-head h3 {
  margin: 0;
  font-size: 1.125rem;
}

.count {
  padding: 0 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.8125rem;
}

.clear {
  margin-left: auto;
}

@media (max-width: 600px) {
  .player {
    grid-template-columns: minmax(0, 1fr);
  }
}

/* The queue: clip, channel, length, remove; the history: time, channel, clip, replay. */
.fixed-cols thead th:nth-child(2) {
  width: 12rem;
}

.fixed-cols thead th:last-child {
  width: 7rem;
}

.queue-cols thead th:nth-child(3) {
  width: 6rem;
}

.history-cols thead th:nth-child(1) {
  width: 6rem;
}
</style>
