<template>
  <!-- 兌換時播放: one table for what each reward plays on a redemption (sound + video/GIF); the files themselves are
       on the sound and media pages. -->
  <FullPage>
    <div class="sources">
      <span v-if="showSounds">{{ t('rewardPlayback.soundOverlay') }}<ObsStatusLink overlay="/overlay/sound/" /></span>
      <span v-if="showMedia">{{ t('rewardPlayback.mediaOverlay') }}<ObsStatusLink overlay="/overlay/alerts/" /></span>
      <!-- Applies to redemptions that arrive from now on. -->
      <span v-if="autoSettle !== undefined" class="settle">
        <ToggleSwitch :model-value="autoSettle" input-id="auto-settle" @update:model-value="setAutoSettle" />
        <label for="auto-settle">{{ t('rewardPlayback.autoSettle') }}</label>
      </span>
    </div>

    <p v-if="rewardError" role="alert">{{ rewardError }}</p>
    <p v-if="loading && !rewardError">{{ t('app.loading') }}</p>
    <p v-else-if="!rows.length && !rewardError">{{ t('screenTools.rules.noRewards') }}</p>

    <div v-if="rows.length" class="tbl-wrap">
      <ShownList whole skip v-slot="{ items }" :items="rows" head-class="tbl-top" :label="t('shownList.search.rewardPlayback')" :text="(row) => row.title">
      <table class="table playback-table">
        <thead>
          <tr>
            <th scope="col">{{ t('screenTools.rules.reward') }}</th>
            <th v-if="showSounds" scope="col">{{ t('rewardPlayback.sound') }}</th>
            <th v-if="showMedia" scope="col">{{ t('screenTools.rules.media') }}</th>
            <th v-if="showMedia" scope="col">{{ t('screenTools.rules.position') }}</th>
            <th v-if="showMedia" scope="col">{{ t('rewardPlayback.videoVolume') }}</th>
            <th scope="col"><span class="sr-only">{{ t('screenTools.media.actions') }}</span></th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in items" :key="row.id" :data-reward="row.id">
            <th :id="`reward-name-${row.id}`" scope="row">
              <span v-if="row.color" class="swatch" :style="{ background: row.color }" aria-hidden="true"></span>{{ row.title }}
              <div v-if="row.isCheckin && canTest(row.id)" class="muted checkin-note">{{ t('rewardPlayback.checkinManaged') }}</div>
              <div v-else-if="settleNote(row.id)" class="muted checkin-note">{{ t(settleNote(row.id)!) }}</div>
            </th>
            <template v-if="row.isCheckin && !canTest(row.id)">
              <td :colspan="controlCols"><span class="muted">{{ t('rewardPlayback.checkinManaged') }}</span></td>
              <td class="end"></td>
            </template>
            <template v-else>
              <td :data-label="t('rewardPlayback.sound')" v-if="showSounds">
                <!-- Several sounds: one is picked at random for each redemption, never the same twice in a row. -->
                <MultiSelect
                  :model-value="soundsOf(row.id)"
                  :options="soundOptions"
                  :filter="soundOptions.length > 15"
                  option-label="label"
                  option-value="value"
                  display="chip"
                  :placeholder="t('sound.silent')"
                  :max-selected-labels="3"
                  :aria-labelledby="`reward-name-${row.id}`"
                  @update:model-value="(ids: string[]) => setSounds(row.id, ids)"
                />
              </td>
              <td :data-label="t('screenTools.rules.media')" class="media-cell" v-if="showMedia">
                <Select
                  :model-value="ruleOf(row.id)?.media_id ?? null"
                  :options="media"
                  :filter="media.length > 15"
                  option-label="title"
                  option-value="id"
                  :placeholder="t('screenTools.rules.none')"
                  :aria-label="t('screenTools.rules.mediaFor', { reward: row.title })"
                  show-clear
                  @update:model-value="(id: string | null) => setMedia(row.id, id)"
                />
              </td>
              <td :data-label="t('screenTools.rules.position')" v-if="showMedia">
                <Select
                  :model-value="ruleOf(row.id)?.position ?? 'bottom_right'"
                  :options="POSITIONS"
                  :option-label="(p: Position) => t(`screenTools.rules.positions.${p}`)"
                  :aria-label="t('screenTools.rules.positionFor', { reward: row.title })"
                  :disabled="!ruleOf(row.id)"
                  @update:model-value="(position: Position) => saveRule(row.id, { position })"
                />
              </td>
              <td :data-label="t('rewardPlayback.videoVolume')" v-if="showMedia">
                <span v-if="!ruleOf(row.id)" class="muted">{{ EMPTY }}</span>
                <span v-else-if="isGif(row.id)" class="muted">{{ t('rewardPlayback.gifNoAudio') }}</span>
                <span v-else class="volume">
                  <Checkbox
                    :model-value="ruleOf(row.id)!.volume == null"
                    :input-id="`follow-${row.id}`"
                    binary
                    @update:model-value="(follow: boolean) => saveRule(row.id, { volume: follow ? null : 100 })"
                  />
                  <label :for="`follow-${row.id}`">{{ t('screenTools.rules.followMaster') }}</label>
                  <InputNumber
                    v-if="ruleOf(row.id)!.volume != null"
                    :model-value="ruleOf(row.id)!.volume"
                    :min="0"
                    :max="100"
                    :max-fraction-digits="0"
                    suffix="%"
                    :aria-label="t('screenTools.rules.volumeFor', { reward: row.title })"
                    @update:model-value="(v: number | null) => v !== null && saveRule(row.id, { volume: v })"
                  />
                </span>
              </td>
              <td class="end">
                <Button
                  :label="t(testing === row.id ? 'sound.stopInObs' : 'sound.playInObs')"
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
      </ShownList>
      <div class="tbl-foot">
        <span class="muted">{{ t('rewardPlayback.filesHint') }}</span>
      </div>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputNumber from 'openvue/inputnumber'
import MultiSelect from 'openvue/multiselect'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, onBeforeUnmount, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from './ShownList.vue'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { soundLabel } from './combo'
import { useModules } from './features'
import FullPage from './FullPage.vue'
import { errorToast, successToast } from './toasts'
import ObsStatusLink from './ObsStatusLink.vue'
import { EMPTY } from './units'

type Position = Schemas['MediaPosition']
type Rule = Schemas['MediaRuleBody']
const DEFAULT = 'default'
const POSITIONS: Position[] = ['top_left', 'top_right', 'bottom_left', 'bottom_right', 'center', 'full']

const { t } = useI18n()
const toast = useToast()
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

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const report = (e: unknown) => toast.add(errorToast(message(e)))

const loading = computed(() => !rewards.value && !rows.value.length)

const soundOptions = computed(() => (library.value?.sounds ?? []).map((s) => ({ value: s.id, label: soundLabel(s, t) })))

// The sounds a reward picks from: a slot holds one ID (or silent) or several; none means it plays nothing.
const soundsOf = (rewardId: string): string[] => {
  const chosen = library.value?.slots[`reward.${rewardId}`]
  if (Array.isArray(chosen)) return chosen
  return chosen && chosen !== 'silent' ? [chosen] : []
}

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

async function setAutoSettle(on: boolean) {
  const before = autoSettle.value
  autoSettle.value = on
  try {
    await api(client.PUT('/api/admin/redemptions/auto-settle', { body: on }))
  } catch (e) {
    autoSettle.value = before
    report(e)
  }
}

// Serialize media rule PUT/DELETE calls so each edit builds from the latest saved state.
let ruleQueue: Promise<unknown> = Promise.resolve()
function serialRule(task: () => Promise<void>) {
  ruleQueue = ruleQueue.then(task).catch(report)
  return ruleQueue
}

async function setSounds(rewardId: string, ids: string[]) {
  const slot = `reward.${rewardId}`
  // None: back to its default (nothing); one: that sound; more: a list to pick from.
  const body = ids.length > 1 ? { sound: null, sounds: ids } : { sound: ids[0] ?? null }
  try {
    await api(client.PUT('/api/admin/sounds/slots/{slot}', { params: { path: { slot } }, body }))
    if (library.value) {
      const slots = { ...library.value.slots }
      if (ids.length === 0) delete slots[slot]
      else slots[slot] = ids.length > 1 ? ids : ids[0]
      library.value = { ...library.value, slots }
    }
  } catch (e) {
    report(e)
  }
}

const saveRule = (rewardId: string, patch: Partial<Schemas['MediaRuleInput']>) =>
  serialRule(async () => {
    const rule = ruleOf(rewardId)
    if (!rule) return
    await api(
      client.PUT('/api/admin/screen-tools/media-rules/{reward_id}', {
        params: { path: { reward_id: rewardId } },
        body: { media_id: rule.media_id, position: rule.position, volume: rule.volume ?? null, ...patch },
      }),
    )
    rules.value = await api(client.GET('/api/admin/screen-tools/media-rules'))
  })

const setMedia = (rewardId: string, mediaId: string | null) =>
  serialRule(async () => {
    if (mediaId === null) {
      await api(client.DELETE('/api/admin/screen-tools/media-rules/{reward_id}', { params: { path: { reward_id: rewardId } } }))
    } else {
      const rule = ruleOf(rewardId)
      await api(
        client.PUT('/api/admin/screen-tools/media-rules/{reward_id}', {
          params: { path: { reward_id: rewardId } },
          body: { media_id: mediaId, position: rule?.position ?? 'bottom_right', volume: rule?.volume ?? null },
        }),
      )
    }
    rules.value = await api(client.GET('/api/admin/screen-tools/media-rules'))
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
    if (hasSound || hasMedia) toast.add(successToast(t('sound.playedInObs')))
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

void api(client.GET('/api/admin/checkin/rewards')).then(
  (r) => (rewards.value = r),
  (e: unknown) => (rewardError.value = message(e)),
)
void api(client.GET('/api/admin/redemptions/auto-settle')).then((on) => (autoSettle.value = on), report)
// Only for the notes above: without the scope to read them, none show.
void api(client.GET('/api/admin/rewards')).then(
  (r) => (channelRewards.value = r),
  () => {},
)
void api(client.GET('/api/admin/checkin/settings')).then(
  (s) => (checkinRewardId.value = s.reward_id ?? null),
  () => {},
)
if (showSounds.value) void api(client.GET('/api/admin/sounds')).then((l) => (library.value = l), report)
if (showMedia.value) {
  void api(client.GET('/api/admin/screen-tools/media')).then((m) => (media.value = m), report)
  void api(client.GET('/api/admin/screen-tools/media-rules')).then((r) => (rules.value = r), report)
}
</script>

<style scoped>
.sources {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1.5rem;
  align-items: center;
}

.sources span {
  display: inline-flex;
  gap: 0.5rem;
  align-items: center;
}

.settle {
  margin-inline-start: auto;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.checkin-note {
  font-weight: 400;
  font-size: 0.75rem;
}

.swatch {
  display: inline-block;
  width: 0.875rem;
  height: 0.875rem;
  margin-inline-end: 0.5rem;
  border-radius: 0.25rem;
  vertical-align: -0.125rem;
}

.playback-table :deep(.p-select) {
  min-width: 0;
  max-width: 14rem;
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

.volume {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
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

/* Six columns of controls: closer together, with the play button's words on two lines, before the card scrolls. */
@container view (max-width: 60rem) {
  .tbl-wrap > .playback-table thead th,
  .tbl-wrap > .playback-table tbody :is(th, td) {
    padding-inline: 0.25rem;
  }

  .playback-table td.media-cell {
    min-width: 0;
  }

  .playback-table .end :deep(.p-button) {
    max-width: 6.5rem;
    padding-inline: 0.375rem;
    white-space: normal;
  }
}
</style>
