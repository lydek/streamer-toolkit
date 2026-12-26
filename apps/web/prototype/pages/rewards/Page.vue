<template>
  <!-- 頻道點數 › 獎勵: the channel point rewards on Twitch. The toolkit's own can be switched; those made in the Twitch
       dashboard are read-only here (Twitch lets an app change only the rewards it made). -->
  <FullPage :status="status">
    <div class="rewards">
      <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="reloadRewards" />
      <section class="tbl-wrap" aria-labelledby="rw-heading">
        <ShownList ref="found" skip :items="rewards ?? []" head-class="tbl-top" :label="t('shownList.search.rewards')" :text="(r) => r.title">
        <template #head>
          <h3 id="rw-heading" class="tbl-head">{{ t('rewards.heading') }}</h3>
          <span v-if="full" class="sub">{{ t('rewards.full', { max: limits.rewards.maxRewards }) }}</span>
        </template>
        <template #action>
          <Button ref="addButton" :label="t('rewards.add')" icon="pi pi-plus" :disabled="!rewards || full" @click="found?.reveal(), edit()" />
        </template>
        <template #default="{ items }">
        <p v-if="!rewards && !loadFailed" class="empty-cell">{{ t('app.loading') }}</p>
        <div v-else-if="rewards && !rewards.length" class="empty"><i class="pi pi-star" aria-hidden="true"></i><b>{{ t('rewards.empty') }}</b></div>
        <table v-else-if="rewards" class="fixed-cols table">
          <thead>
            <tr>
              <th scope="col">{{ t('rewards.reward') }}</th>
              <th scope="col" class="num">{{ t('rewards.cost') }}</th>
              <th scope="col">{{ t('rewards.cooldown') }}</th>
              <th scope="col">{{ t('rewards.drawer.heading') }}</th>
              <th scope="col">{{ t('rewards.state.heading') }}</th>
              <th scope="col"><span class="sr-only">{{ t('rewards.actions') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="r in items" :key="r.id" :data-reward="r.id" :class="{ ro: !r.manageable }">
              <th scope="row" :data-label="t('rewards.reward')">
                <button type="button" class="name" :aria-label="t('rewards.drawer.open', { name: r.title })" @click="openDrawer(r)">
                  <span class="swatch" :style="{ background: r.background_color }" aria-hidden="true"></span>
                  <span>
                    <b>{{ r.title }}</b>
                    <small>{{ detail(r) }}</small>
                  </span>
                </button>
              </th>
              <td :data-label="t('rewards.cost')" class="num">{{ n(r.cost) }}</td>
              <td :data-label="t('rewards.cooldown')">{{ cooldown(r.cooldown_seconds) }}</td>
              <td :data-label="t('rewards.drawer.heading')">
                <Button
                  v-if="bindings.count(r.id)"
                  :label="t('rewards.drawer.count', { count: bindings.count(r.id) })"
                  :aria-label="t('rewards.drawer.countLabel', { name: r.title, count: bindings.count(r.id) })"
                  text
                  class="count"
                  @click="openDrawer(r)"
                />
                <Button
                  v-else
                  :label="t('rewards.drawer.add')"
                  :aria-label="t('rewards.drawer.addLabel', { name: r.title })"
                  text
                  class="count"
                  @click="openDrawer(r, true)"
                />
              </td>
              <template v-if="r.manageable">
                <td :data-label="t('rewards.state.heading')">
                  <Select
                    :model-value="picked?.id === r.id ? picked.state : stateOf(r)"
                    :options="STATES"
                    :option-label="(s: State) => t(`rewards.state.${s}`)"
                    :aria-label="t('rewards.state.label', { name: r.title })"
                    :disabled="busy.has(r.id)"
                    @update:model-value="setState(r, $event)"
                  />
                </td>
                <td class="num">
                  <Button icon="pi pi-pencil" text :aria-label="t('rewards.editLabel', { name: r.title })" @click="edit(r)" />
                </td>
              </template>
              <template v-else>
                <td class="muted">{{ t('rewards.dashboardOnly') }}</td>
                <td class="num">
                  <Button :label="t('rewards.takeover.button')" text :disabled="full" @click="takeover?.open(r, titles)" />
                </td>
              </template>
            </tr>
          </tbody>
        </table>
        <p class="note">{{ t('rewards.note') }}</p>
        </template>
        </ShownList>
      </section>
    </div>
    <RewardDrawer ref="drawer" :rewards="rewards ?? []" :store="bindings" :catalog="catalog" :saving="busy" @state="setState" @edit="edit" />
    <RewardDialog ref="dialog" @saved="reload" />
    <TakeoverDialog ref="takeover" @done="reloadAll" />
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, shallowRef, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { EMPTY } from '../../../src/admin/units'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import ShownList from '../../../src/admin/ShownList.vue'
import { useRoute, useRouter } from 'vue-router'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import limits from '../../../src/api/limits.json'
import FullPage from '../../../src/admin/FullPage.vue'
import { errorToast } from '../../../src/admin/toasts'
import { useReloadOnTwitchReady } from '../../../src/admin/useReloadOnTwitchReady'
import RewardDialog from '../../../src/admin/RewardDialog.vue'
import TakeoverDialog from '../../../src/admin/TakeoverDialog.vue'
import RewardDrawer from './RewardDrawer.vue'
import { type Binding, type Catalog, SAMPLES, SAMPLE_COMBOS, useBindings } from './bindings'
import { keepFocusWhile } from '../../../src/admin/page'
import { latestOnly } from '../../../src/admin/latest'
import { slotSounds } from '../../../src/admin/sounds'

type Reward = Schemas['ChannelReward']

const { t, n } = useI18n()
const found = useTemplateRef<{ reveal: (match?: (r: Reward) => boolean) => void }>('found')
const toast = useToast()
const rewards = shallowRef<Reward[]>()
// The rewards whose change is on its way: each row saves on its own.
const busy = ref(new Set<string>())
keepFocusWhile(() => [...busy.value].join())
// What uses each reward: check-in, 點歌, 隨機點歌, a reward sound, a reward video or GIF, an avatar interaction.
const checkinReward = ref<string | null>(null)
const songRewards = shallowRef<{ reward_id?: string | null; random_reward_id?: string | null }>({})
const library = shallowRef<Schemas['SoundLibrary']>()
const media = shallowRef<Schemas['MediaItem'][]>([])
const rules = shallowRef<Schemas['MediaRuleBody'][]>([])
const interactions = shallowRef<Schemas['InteractionBody'][]>([])
const counters = shallowRef<Schemas['CounterBody'][]>([])

const full = computed(() => (rewards.value?.length ?? 0) >= limits.rewards.maxRewards)
const dialog = ref<InstanceType<typeof RewardDialog>>()
const drawer = ref<InstanceType<typeof RewardDrawer>>()
const takeover = ref<InstanceType<typeof TakeoverDialog>>()
const titles = computed(() => rewards.value?.map((x) => x.title) ?? [])
const status = computed(() => {
  if (!rewards.value) return ''
  const on = rewards.value.filter((r) => r.is_enabled)
  return t('rewards.summary', { on: on.length, paused: on.filter((r) => r.is_paused).length })
})

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

function cooldown(seconds?: number | null) {
  if (!seconds) return EMPTY
  return seconds % 60 ? t('rewards.seconds', { n: seconds }) : t('rewards.minutes', { n: seconds / 60 })
}

function detail(r: Reward) {
  if (!r.manageable) return t('rewards.readOnly')
  const parts = [t(r.is_user_input_required ? 'rewards.inputYes' : 'rewards.inputNo')]
  if (r.max_per_stream) parts.push(t('rewards.perStream', { n: r.max_per_stream }))
  if (r.max_per_user_per_stream) parts.push(t('rewards.perUser', { n: r.max_per_user_per_stream }))
  return parts.join(' · ')
}

function usedBy(id: string) {
  const uses: string[] = []
  if (checkinReward.value === id) uses.push(t('rewards.used.checkin'))
  if (songRewards.value.reward_id === id) uses.push(t('rewards.used.songs'))
  if (songRewards.value.random_reward_id === id) uses.push(t('rewards.used.random_song'))
  for (const i of interactions.value) {
    if (i.triggers.some((tr) => tr.kind === 'reward' && tr.reward_id === id)) uses.push(t('rewards.used.avatar', { name: i.name }))
  }
  for (const sound of slotSounds(library.value?.slots[`reward.${id}`])) {
    const name = library.value?.sounds.find((s) => s.id === sound)?.label
    if (name) uses.push(t('rewards.used.sound', { name }))
  }
  const rule = rules.value.find((r) => r.reward_id === id)
  // The old file names the video without its file.
  const mediaName = media.value.find((m) => m.id === rule?.media_id)?.title.replace(/（.*）$/, '')
  if (mediaName) uses.push(t('rewards.used.media', { name: mediaName }))
  return uses
}

const load = latestOnly(
  () => api(client.GET('/api/admin/rewards')),
  (list) => {
    rewardsWritten()
    rewards.value = list
  },
)

// Every action bound to a reward, for its drawer: read from what the pages already say, kept in memory when changed.
const bindings = useBindings((id): Binding[] => {
  const seeds: Binding[] = []
  if (checkinReward.value === id) seeds.push({ id: `${id}:checkin`, kind: 'checkin', enabled: true })
  if (songRewards.value.reward_id === id) seeds.push({ id: `${id}:song`, kind: 'song', enabled: true, value: 'request' })
  if (songRewards.value.random_reward_id === id) seeds.push({ id: `${id}:song-random`, kind: 'song', enabled: true, value: 'random' })
  for (const sound of slotSounds(library.value?.slots[`reward.${id}`])) seeds.push({ id: `${id}:sound:${sound}`, kind: 'sound', enabled: true, value: sound })
  const rule = rules.value.find((r) => r.reward_id === id)
  if (rule) seeds.push({ id: `${id}:media`, kind: 'media', enabled: true, value: rule.media_id })
  for (const i of interactions.value) {
    if (i.triggers.some((tr) => tr.kind === 'reward' && tr.reward_id === id)) seeds.push({ id: `${id}:avatar:${i.id}`, kind: 'avatar', enabled: true, value: i.id })
  }
  return [...seeds, ...(SAMPLES[id] ?? [])]
})

const catalog = computed<Catalog>(() => ({
  sound: (library.value?.sounds ?? []).map((s) => ({ value: s.id, label: s.label })),
  soundCombo: SAMPLE_COMBOS,
  media: media.value.map((m) => ({ value: m.id, label: m.title })),
  avatar: interactions.value.map((i) => ({ value: i.id, label: i.name })),
  checkin: [],
  song: [
    { value: 'request', label: t('rewards.used.songs') },
    { value: 'random', label: t('rewards.used.random_song') },
  ],
  counter: counters.value.map((c) => ({ value: c.id, label: c.name })),
}))

const openDrawer = (r: Reward, add = false) => drawer.value?.open(r.id, add)

function edit(r?: Reward) {
  dialog.value?.open(r, titles.value, r ? usedBy(r.id) : [])
}

function reload() {
  const before = new Set((rewards.value ?? []).map((r) => r.id))
  load()
    .then(() => {
      // A reward just made may be on another page.
      const made = rewards.value?.find((r) => !before.has(r.id))
      if (made) found.value?.reveal((r) => r.id === made.id)
    })
    .catch((e: unknown) => toast.add(errorToast(message(e))))
}

// One choice for the two switches Twitch has: paused only means something while it is enabled.
type State = 'on' | 'paused' | 'off'
const STATES: State[] = ['on', 'paused', 'off']
const stateOf = (r: Reward): State => (!r.is_enabled ? 'off' : r.is_paused ? 'paused' : 'on')
// The select keeps what was picked until its value changes: it is given the pick for a moment, so that a refused one goes back.
const picked = ref<{ id: string; state: State }>()
async function setState(r: Reward, s: State) {
  const mine = { id: r.id, state: s }
  picked.value = mine
  await change(r, s === 'off' ? { is_enabled: false } : { is_enabled: true, is_paused: s === 'paused' })
  await nextTick()
  if (picked.value?.id === mine.id && picked.value.state === s) picked.value = undefined
}

async function change(r: Reward, body: { is_enabled?: boolean; is_paused?: boolean }) {
  if (busy.value.has(r.id)) return
  busy.value.add(r.id)
  try {
    await api(client.PATCH('/api/admin/rewards/{id}', { params: { path: { id: r.id } }, body }))
    await load()
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    busy.value.delete(r.id)
  }
}

// Each is only for the "used by" column; one failing leaves its part out.
function loadUses() {
  void api(client.GET('/api/admin/checkin/settings')).then((s) => (checkinReward.value = s.reward_id ?? null), () => {})
  void api(client.GET('/api/admin/song-rules')).then((s) => (songRewards.value = s.rules), () => {})
  void api(client.GET('/api/admin/sounds')).then((l) => (library.value = l), () => {})
  void api(client.GET('/api/admin/screen-tools/media')).then((m) => (media.value = m), () => {})
  void api(client.GET('/api/admin/screen-tools/media-rules')).then((r) => (rules.value = r), () => {})
  void api(client.GET('/api/admin/avatar/interactions')).then((i) => (interactions.value = i), () => {})
  void api(client.GET('/api/admin/counters')).then((c) => (counters.value = c), () => {})
}

// A takeover also moves what used the original.
function reloadAll() {
  reload()
  loadUses()
}

// 「新增獎勵」 from the home drawer comes as `?new=1`: once the list is read, and while there is room, the add dialog
// opens as from the page's own button (focused first, so closing the dialog returns there).
const route = useRoute()
const router = useRouter()
const addButton = ref<{ $el: HTMLElement }>()
const { failed: loadFailed, invalidate: rewardsWritten, reload: reloadRewards } = useReloadOnTwitchReady(
  () => api(client.GET('/api/admin/rewards')),
  async (list) => {
    rewards.value = list
    if (route.query.new !== '1') return
    await router.replace({ query: {} })
    if (full.value) return
    await nextTick()
    addButton.value?.$el.focus()
    edit()
  },
)
loadUses()
</script>

<style scoped>
.rewards {
  max-width: 68rem;
}

.sub,
.muted,
small {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

/* The reward's name opens its drawer: a button that reads as the plain name. */
.name {
  display: inline-flex;
  gap: 0.625rem;
  align-items: center;
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  font-weight: 400;
  text-align: start;
  cursor: pointer;
}

.name:hover b {
  text-decoration: underline;
}

.count {
  padding-inline: 0.5rem;
}

.name > span:last-child {
  display: grid;
}

.swatch {
  flex: none;
  width: 2rem;
  height: 2rem;
  border-radius: 0.25rem;
}

.used {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.used span {
  padding: 0.0625rem 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.8125rem;
}

.num {
  text-align: end;
}

/* The two switch columns: one width, the name and the switch (or the read-only note over both) centred. The pencil
   column stays at the right edge. On a narrow page each value sits under its own name, as in the other cards. */
@container view not (max-width: 45rem) {
  .sw {
    width: 5.5rem;
    text-align: center;
  }
}

.note {
  margin: 0;
  padding: 0.75rem 1.25rem 1rem;
}

.table td:nth-child(3) {
  white-space: nowrap;
}

/* Narrow: the reward is one value among the others, under its column's name, as the old file. */
@container view (max-width: 45rem) {
  .table:has(th[data-label]) tbody tr > th[data-label] {
    grid-column: auto;
  }

  /* The read-only note shares its line with 接管. */
  .table.table tbody td.muted:not([data-label]) {
    grid-column: 1 / -2;
    justify-self: start;
    text-align: start;
  }

  .table th[data-label]::before {
    content: attr(data-label);
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }
}

.fixed-cols thead th:nth-child(2) {
  width: 6rem;
}

.fixed-cols thead th:nth-child(3) {
  width: 8rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 10rem;
}

.fixed-cols thead th:nth-child(5) {
  width: 12.5rem;
}

.fixed-cols thead th:nth-child(6) {
  width: 8rem;
}
</style>
