<template>
  <!-- 兌換時播放: one table for what each reward plays on a redemption (sound + video/GIF); the files themselves are
       on the sound and media pages. -->
  <FullPage>
    <div class="sources">
      <ObsStatusLink v-if="showSounds" :label="t('rewardPlayback.soundSource')" overlay="/overlay/sound/" />
      <ObsStatusLink v-if="showMedia" :label="t('rewardPlayback.mediaSource')" overlay="/overlay/alerts/" />
      <!-- Applies to redemptions that arrive from now on. -->
      <span v-if="autoSettle !== undefined" class="settle">
        <ToggleSwitch :model-value="settles.of('auto', autoSettle)" input-id="auto-settle" @update:model-value="(on: boolean) => settles.click('auto', on, () => setAutoSettle(on))" />
        <label for="auto-settle">{{ t('rewardPlayback.autoSettle') }}</label>
      </span>
    </div>

    <!-- Without what is saved, every reward would look as if it played nothing: no table then. -->
    <LoadFailed v-if="savedFailed" :message="savedFailed" @retry="loadSaved" />
    <template v-else>
    <LoadFailed v-if="rewardError" :message="rewardError" @retry="loadRewards" />
    <p v-else-if="!savedLoaded || (!rewards && !rows.length)">{{ t('app.loading') }}</p>
    <p v-else-if="!rows.length">{{ t('screenTools.rules.noRewards') }}</p>

    <div v-if="savedLoaded && rows.length" class="tbl-wrap">
      <ShownList skip v-slot="{ items }" :items="rows" head-class="tbl-top" :label="t('shownList.search.rewardPlayback')" :text="(row) => row.title">
      <table class="fixed-cols table playback-table">
        <thead>
          <tr>
            <th scope="col" class="w-reward">{{ t('screenTools.rules.reward') }}</th>
            <th v-if="showSounds" scope="col" class="w-pick">{{ t('rewardPlayback.sound') }}</th>
            <th v-if="showMedia" scope="col">{{ t('rewardPlayback.media') }}</th>
            <th v-if="showMedia" scope="col" class="w-pos">{{ t('screenTools.rules.position') }}</th>
            <th v-if="showMedia" scope="col" class="w-vol">{{ t('rewardPlayback.videoVolume') }}</th>
            <th scope="col" class="w-act"><span class="sr-only">{{ t('screenTools.media.actions') }}</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in items" :key="row.id" :data-reward="row.id">
            <th :id="`reward-name-${row.id}`" scope="row" :data-label="t('screenTools.rules.reward')">
              <span class="rw-name">
                <span v-if="row.color" class="swatch" :style="{ background: row.color }" aria-hidden="true"></span>
                <span>
                  {{ row.title }}
                  <span v-if="row.isCheckin && canTest(row.id)" class="muted checkin-note">{{ t('rewardPlayback.checkinManaged') }}</span>
                  <span v-else-if="settleNote(row.id)" class="muted checkin-note">{{ t(settleNote(row.id)!) }}</span>
                </span>
              </span>
            </th>
            <template v-if="row.isCheckin && !canTest(row.id)">
              <td :colspan="controlCols"><span class="muted">{{ t('rewardPlayback.checkinManaged') }}</span></td>
              <td class="end"></td>
            </template>
            <template v-else>
              <td :data-label="t('rewardPlayback.sound')" v-if="showSounds">
                <!-- Several sounds: one is picked at random for each redemption, never the same twice in a row. One
                     sound reads as a plain menu and several as chips with a ＋. -->
                <MultiSelect
                  :class="{ random: soundsOf(row.id).length > 1 }"
                  :dropdown-icon="soundsOf(row.id).length > 1 ? 'pi pi-plus' : undefined"
                  :model-value="shownSounds.of(row.id, soundsOf(row.id))"
                  :options="soundOptions"
                  :filter="soundOptions.length > 15"
                  reset-filter-on-hide
                  option-label="label"
                  option-value="value"
                  :display="soundsOf(row.id).length > 1 ? 'chip' : 'comma'"
                  :placeholder="t('sound.silent')"
                  :max-selected-labels="3"
                  :show-toggle-all="false"
                  :aria-label="t('rewardPlayback.soundFor', { reward: row.title })"
                  @update:model-value="(ids: string[]) => shownSounds.click(row.id, ids, () => setSounds(row.id, ids))"
                />
              </td>
              <td :data-label="t('rewardPlayback.media')" class="media-cell" v-if="showMedia">
                <Select
                  :model-value="shownMedia.of(row.id, ruleOf(row.id)?.media_id ?? '')"
                  :options="[{ id: '', title: t('screenTools.rules.none') }, ...media]"
                  :filter="media.length > 15"
                  reset-filter-on-hide
                  option-label="title"
                  option-value="id"
                  :placeholder="t('screenTools.rules.none')"
                  :aria-label="t('rewardPlayback.mediaFor', { reward: row.title })"
                  @update:model-value="(id: string) => shownMedia.click(row.id, id, () => setMedia(row.id, id || null))"
                />
              </td>
              <td :data-label="t('screenTools.rules.position')" class="position-cell" v-if="showMedia">
                <Select
                  :model-value="shownPositions.of(row.id, ruleOf(row.id)?.position ?? 'bottom_right')"
                  :options="POSITIONS"
                  :option-label="(p: Position) => t(`screenTools.rules.positions.${p}`)"
                  :aria-label="t('screenTools.rules.positionFor', { reward: row.title })"
                  :disabled="!ruleOf(row.id)"
                  @update:model-value="(position: Position) => shownPositions.click(row.id, position, () => saveRule(row.id, { position }))"
                />
              </td>
              <td :data-label="t('rewardPlayback.videoVolume')" v-if="showMedia">
                <span v-if="!ruleOf(row.id)" class="muted">{{ EMPTY }}</span>
                <span v-else-if="isGif(row.id)" class="muted">{{ t('rewardPlayback.gifNoAudio') }}</span>
                <span v-else class="volume">
                  <Checkbox
                    :model-value="follows.of(row.id, ruleOf(row.id)!.volume == null)"
                    :input-id="`follow-${row.id}`"
                    binary
                    @update:model-value="(follow: boolean) => follows.click(row.id, follow, () => saveRule(row.id, { volume: follow ? null : 100 }))"
                  />
                  <label :for="`follow-${row.id}`">{{ t('screenTools.rules.followMaster') }}</label>
                  <span v-if="ruleOf(row.id)!.volume != null" class="slider">
                    <input
                      type="range"
                      min="0"
                      max="100"
                      :value="dragged[row.id] ?? ruleOf(row.id)!.volume!"
                      :aria-label="t('rewardPlayback.volumeFor', { reward: row.title })"
                      @input="dragged[row.id] = Number(($event.target as HTMLInputElement).value)"
                      @change="saveVolume(row.id)"
                    />
                    <output>{{ dragged[row.id] ?? ruleOf(row.id)!.volume }}%</output>
                  </span>
                </span>
              </td>
              <td class="end">
                <Button
                  :label="t(testing === row.id ? 'sound.stopInObs' : 'rewardPlayback.test')"
                  :icon="testing === row.id ? 'pi pi-stop' : 'pi pi-play'"
                  text
                  :aria-describedby="`reward-name-${row.id}`"
                  :disabled="testing !== row.id && !canTest(row.id)"
                  @click="testing === row.id ? stopSound() : testRow(row.id)"
                />
              </td>
            </template>
          </tr>
        </tbody>
      </table>
      <div class="tbl-foot">
        <span class="muted">{{ t('rewardPlayback.filesHint') }}</span>
      </div>
      </ShownList>
    </div>
    </template>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import MultiSelect from 'openvue/multiselect'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, onBeforeUnmount, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from './ShownList.vue'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { soundLabel } from './combo'
import { useModules } from './features'
import FullPage from './FullPage.vue'
import LoadFailed from './LoadFailed.vue'
import { errorToast, infoToast } from './toasts'
import ObsStatusLink from './ObsStatusLink.vue'
import { EMPTY } from './units'
import { slotSounds } from './sounds'
import { useSwitchValues } from './switchValues'

type Position = Schemas['MediaPosition']
type Rule = Schemas['MediaRuleBody']
const DEFAULT = 'default'
const POSITIONS: Position[] = ['top_left', 'top_right', 'bottom_left', 'bottom_right', 'center', 'full']

const { t } = useI18n()
const toast = useToast()
// By reward.
const shownSounds = useSwitchValues<string[]>()
const shownMedia = useSwitchValues<string>()
const shownPositions = useSwitchValues<Position>()
const follows = useSwitchValues()
// 自動處理兌換, the only one of its kind.
const settles = useSwitchValues()
const { hidden } = useModules()
const showSounds = computed(() => !hidden.value.has('/sounds'))
const showMedia = computed(() => !hidden.value.has('/media'))
const controlCols = computed(() => (showSounds.value ? 1 : 0) + (showMedia.value ? 3 : 0))

const library = shallowRef<Schemas['SoundLibrary']>()
const media = shallowRef<Schemas['MediaItem'][]>([])
const rules = shallowRef<Rule[]>([])
const rewards = shallowRef<Schemas['Reward'][]>()
const checkinRewardId = ref<string | null>(null)
const rewardError = ref('')
const savedLoaded = ref(false)
const savedFailed = ref('')

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const report = (e: unknown) => toast.add(errorToast(message(e)))

const soundOptions = computed(() => (library.value?.sounds ?? []).map((s) => ({ value: s.id, label: soundLabel(s, t) })))

// The sounds a reward picks from; none means it plays nothing.
const soundsOf = (rewardId: string) => slotSounds(library.value?.slots[`reward.${rewardId}`])

const ruleOf = (rewardId: string) => rules.value.find((r) => r.reward_id === rewardId)
const itemOf = (rewardId: string) => media.value.find((m) => m.id === ruleOf(rewardId)?.media_id)
const isGif = (rewardId: string) => itemOf(rewardId)?.format === 'gif'

// Channel rewards, plus any reward IDs with a saved sound or media rule that Twitch no longer lists (shown by ID).
const rows = computed(() => {
  const titles = new Map((rewards.value ?? []).map((r) => [r.id, r.title]))
  const ids = [
    ...(rewards.value ?? []).map((r) => r.id),
    ...(showSounds.value
      ? Object.keys(library.value?.slots ?? {}).flatMap((s) => (s.startsWith('reward.') ? [s.slice(7)] : []))
      : []),
    ...(showMedia.value ? rules.value.map((r) => r.reward_id) : []),
  ]
  return [...new Set(ids)].map((id) => ({
    id,
    title: titles.get(id) ?? id,
    // Twitch's background color; none for a reward shown by its ID.
    color: titles.has(id) ? channelRewards.value.find((r) => r.id === id)?.background_color : undefined,
    isCheckin: Boolean(checkinRewardId.value && id === checkinRewardId.value),
  }))
})

const canTest = (rewardId: string) =>
  (showSounds.value && soundsOf(rewardId).length > 0) || (showMedia.value && Boolean(ruleOf(rewardId)))

// The slider shows where it is while dragged and saves once when let go.
const dragged = reactive<Record<string, number>>({})
async function saveVolume(rewardId: string) {
  const volume = dragged[rewardId]!
  await saveRule(rewardId, { volume })
  // Moved again meanwhile: that move has its own save. Else it shows what is saved, also when this was refused.
  if (dragged[rewardId] === volume) delete dragged[rewardId]
}

// Settling redemptions by what they played: on unless turned off; Twitch lets only the toolkit's own rewards, and
// only ones whose redemptions wait in the queue, be settled.
const autoSettle = ref<boolean>()
const channelRewards = shallowRef<Schemas['ChannelReward'][]>([])
function settleNote(rewardId: string) {
  const reward = channelRewards.value.find((r) => r.id === rewardId)
  if (!autoSettle.value || !reward || !canTest(rewardId)) return undefined
  if (!reward.manageable) return 'rewardPlayback.needsTakeover'
  if (reward.skip_queue) return 'rewardPlayback.skipsQueue'
  return undefined
}

// One save at a time, so each edit builds from the latest saved state and no older answer replaces a newer one.
let queue: Promise<unknown> = Promise.resolve()
function serial(task: () => Promise<void>) {
  queue = queue.then(task).catch(report)
  return queue
}

const setAutoSettle = (on: boolean) =>
  serial(async () => {
    await api(client.PUT('/api/admin/redemptions/auto-settle', { body: on }))
    autoSettle.value = on
  })

const setSounds = (rewardId: string, ids: string[]) =>
  serial(async () => {
    const slot = `reward.${rewardId}`
    // None: back to its default (nothing); one: that sound; more: a list to pick from.
    const body = ids.length > 1 ? { sound: null, sounds: ids } : { sound: ids[0] ?? null }
    await api(client.PUT('/api/admin/sounds/slots/{slot}', { params: { path: { slot } }, body }))
    if (library.value) {
      const slots = { ...library.value.slots }
      if (ids.length === 0) delete slots[slot]
      else slots[slot] = ids.length > 1 ? ids : ids[0]
      library.value = { ...library.value, slots }
    }
  })

// What the Host answers to a save, in the rule's place: read again instead, a read that fails would leave the old one,
// and the next save would write that back.
function keepRule(rule: Rule) {
  rules.value = ruleOf(rule.reward_id) ? rules.value.map((r) => (r.reward_id === rule.reward_id ? rule : r)) : [...rules.value, rule]
}

const saveRule = (rewardId: string, patch: Partial<Schemas['MediaRuleInput']>) =>
  serial(async () => {
    const rule = ruleOf(rewardId)
    if (!rule) return
    keepRule(
      await api(
        client.PUT('/api/admin/screen-tools/media-rules/{reward_id}', {
          params: { path: { reward_id: rewardId } },
          body: { media_id: rule.media_id, position: rule.position, volume: rule.volume ?? null, ...patch },
        }),
      ),
    )
  })

const setMedia = (rewardId: string, mediaId: string | null) =>
  serial(async () => {
    if (mediaId === null) {
      await api(client.DELETE('/api/admin/screen-tools/media-rules/{reward_id}', { params: { path: { reward_id: rewardId } } }))
      rules.value = rules.value.filter((r) => r.reward_id !== rewardId)
    } else {
      const rule = ruleOf(rewardId)
      keepRule(
        await api(
          client.PUT('/api/admin/screen-tools/media-rules/{reward_id}', {
            params: { path: { reward_id: rewardId } },
            body: { media_id: mediaId, position: rule?.position ?? 'bottom_right', volume: rule?.volume ?? null },
          }),
        ),
      )
    }
  })

const testing = ref<string>()
let ended: ReturnType<typeof setTimeout> | undefined
function testOver() {
  clearTimeout(ended)
  testing.value = undefined
}
onBeforeUnmount(() => clearTimeout(ended))

async function testRow(rewardId: string) {
  // A test plays one of the reward's sounds, picked like a redemption would.
  const choices = showSounds.value ? soundsOf(rewardId) : []
  const soundId = choices[Math.floor(Math.random() * choices.length)] ?? DEFAULT
  const hasSound = choices.length > 0
  const hasMedia = showMedia.value && Boolean(ruleOf(rewardId))
  try {
    if (hasSound) {
      await api(client.POST('/api/admin/sounds/{id}/play', { params: { path: { id: soundId } } }))
      testOver()
      testing.value = rewardId
      const ms = library.value?.sounds.find((s) => s.id === soundId)?.duration_ms
      if (ms) ended = setTimeout(testOver, ms)
    }
    if (hasMedia) {
      await api(client.POST('/api/admin/screen-tools/media-rules/{reward_id}/test', { params: { path: { reward_id: rewardId } } }))
    }
    if (hasSound || hasMedia) toast.add(infoToast(t('rewardPlayback.tested')))
  } catch (e) {
    report(e)
  }
}

async function stopSound() {
  try {
    await api(client.POST('/api/admin/sounds/stop'))
    testOver()
  } catch (e) {
    report(e)
  }
}

/** What each reward plays, with the files to pick from. */
async function loadSaved() {
  try {
    const [settle, sounds, files, saved] = await Promise.all([
      api(client.GET('/api/admin/redemptions/auto-settle')),
      showSounds.value ? api(client.GET('/api/admin/sounds')) : undefined,
      showMedia.value ? api(client.GET('/api/admin/screen-tools/media')) : [],
      showMedia.value ? api(client.GET('/api/admin/screen-tools/media-rules')) : [],
    ])
    autoSettle.value = settle
    library.value = sounds
    media.value = files
    rules.value = saved
    savedLoaded.value = true
    savedFailed.value = ''
  } catch (e) {
    savedFailed.value = message(e)
  }
}
void loadSaved()
async function loadRewards() {
  try {
    rewards.value = await api(client.GET('/api/admin/checkin/rewards'))
    rewardError.value = ''
  } catch (e) {
    rewardError.value = message(e)
  }
}
void loadRewards()
// Only for the notes above: without the scope to read them, none show.
void api(client.GET('/api/admin/rewards')).then(
  (r) => (channelRewards.value = r),
  () => {},
)
void api(client.GET('/api/admin/checkin/settings')).then(
  (s) => (checkinRewardId.value = s.reward_id ?? null),
  () => {},
)
</script>

<style scoped>
.w-reward {
  width: 13rem;
}

.w-pick {
  width: 12rem;
}

.w-pos {
  width: 11.5rem;
}

.w-vol {
  width: 9rem;
}

/* 停止播放, the longer of its button's two names. */
.w-act {
  width: 8rem;
}

.slider {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.slider input {
  width: 7rem;
  min-width: 0;
  flex-shrink: 1;
  accent-color: var(--p-primary-color);
}

.slider output {
  min-width: 2.5rem;
}

.sources {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  align-items: center;
}

.settle {
  display: flex;
  gap: 0.5rem;
  align-items: center;
  margin-left: auto;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.checkin-note {
  display: block;
  font-weight: 400;
  font-size: 0.75rem;
}

.rw-name {
  display: inline-flex;
  gap: 0.75rem;
  align-items: center;
}

.swatch {
  flex: none;
  width: 2rem;
  height: 2rem;
  border-radius: 0.25rem;
}

/* The random list: chips without the box. */
.random {
  border-color: transparent;
  background: none;
}

.random :deep(.p-chip-remove-icon) {
  display: none;
}

.playback-table :deep(.p-multiselect) {
  min-width: 0;
  max-width: 100%;
}

.playback-table .end :deep(.p-button .p-button-label) {
  position: static;
  width: auto;
  height: auto;
  overflow: visible;
  clip-path: none;
}

/* Narrow: the reward is one value among the others, under its column's name. */
@container view (max-width: 45rem) {
  .table.playback-table tbody td:has(.random) {
    grid-template-columns: auto minmax(0, 1fr);
    align-items: center;
  }

  .table.playback-table tbody td:has(.random)::before {
    grid-column: 1 / -1;
  }

  .table:has(th[data-label]) tbody tr > th[data-label] {
    grid-column: auto;
  }

  .table th[data-label]::before {
    content: attr(data-label);
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }
}

.playback-table :deep(.p-select) {
  min-width: 0;
  max-width: 10.5rem;
}

/* One width for every position, whatever its label, so the column lines up. */
.playback-table td.position-cell :deep(.p-select) {
  width: min(10rem, 100%);
}

/* A video's name carries its file name: the select takes what the other columns leave, and its value never widens
   the table. */
.playback-table td.media-cell {
  width: 30%;
  min-width: 8rem;
}

.playback-table td.media-cell :deep(.p-select) {
  width: 100%;
  max-width: none;
  contain: inline-size;
}

/* Narrow: the rows are cards, where a share of the cell would leave the select a sliver. */
@container view (max-width: 45rem) {
  .playback-table td.media-cell {
    width: auto;
  }
}

@container view (min-width: 60rem) {
  .volume {
    min-width: 9rem;
  }
}

/* The reward's column keeps its width whether or not a row carries the settle note, so the switch at the top does not
   move the columns. */
@container view (min-width: 45.01rem) {
  .playback-table tbody th[scope='row'] {
    width: 13rem;
  }
}

.playback-table td:nth-child(2) {
  white-space: nowrap;
}

.volume {
  display: grid;
  min-width: 7rem;
  grid-template-columns: auto minmax(0, 1fr);
  font-size: 0.8125rem;
  align-items: center;
  gap: 0.25rem 0.5rem;
}

.volume .slider {
  grid-column: 1 / -1;
  min-width: 0;
}

.volume .slider input {
  width: 100%;
  max-width: 7rem;
}

.playback-table :is(th, td) {
  padding-inline: 0.375rem;
}

.playback-table .random :deep(.p-multiselect-label) {
  padding-inline: 0;
}

.playback-table .random :deep(.p-multiselect-dropdown) {
  width: 1.75rem;
}

.volume :deep(.p-inputnumber-input) {
  width: 5rem;
}

.end {
  text-align: right;
  white-space: nowrap;
}

.playback-table td[colspan] .muted {
  white-space: normal;
}

/* Six columns of controls between the cards and a wide page: set widths, the video's name takes the rest, the
   follow box's words in small type on its line, and the play button keeps only its icon. */
@container view (min-width: 45.0625rem) and (max-width: 60rem) {
  .playback-table.fixed-cols {
    table-layout: fixed;
  }

  .w-reward {
    width: 7.5rem;
  }

  .w-pick {
    width: 9.5rem;
  }

  .w-pos {
    width: 10.25rem;
  }

  .w-vol {
    width: 8rem;
  }

  .w-act {
    width: 3rem;
  }

  .tbl-wrap > .playback-table thead th,
  .tbl-wrap > .playback-table tbody :is(th, td) {
    padding-inline: 0.25rem;
  }

  .playback-table tbody th[scope='row'] {
    width: auto;
  }

  .playback-table td.media-cell {
    width: auto;
    min-width: 0;
  }

  .playback-table td.position-cell :deep(.p-select) {
    width: 100%;
  }

  .volume label {
    font-size: 0.75rem;
    white-space: nowrap;
  }

  .playback-table .end :deep(.p-button .p-button-label) {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
}
</style>
