<template>
  <!-- 點歌規則: who can request, how often, how titles are matched, and what the chat bot replies
       (docs/modules/songs.md). Each change is saved at once and applies to requests from then on. -->
  <FullPage :status="t('songRules.summary')">
    <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="retry" />
    <p v-else-if="!form">{{ t('app.loading') }}</p>
    <!-- The rules and the bot's replies are not set at once: one at a time. -->
    <Tabs v-else v-model:value="section" class="page-sections song-rules">
      <TabList>
        <Tab value="rules">{{ t('pages.songRules.name') }}</Tab>
        <Tab value="replies">{{ t('songRules.replies') }}</Tab>
      </TabList>
      <TabPanels>
        <TabPanel value="rules">
          <FormPanel>
            <FormRow :label="t('songRules.fuzzy')" label-id="sr-fuzzy" end>
              <ToggleSwitch v-model="form.rules.fuzzy" aria-labelledby="sr-fuzzy" @update:model-value="save" />
            </FormRow>
            <FormRow :label="t('songRules.perViewer')" input-id="sr-per-viewer" end>
              <span class="unit-field">
                <InputNumber
                  v-model="form.rules.per_viewer"
                  input-id="sr-per-viewer"
                  :min="1"
                  :max="limits.songs.perViewerMax"
                  :max-fraction-digits="0"
                  :use-grouping="false"
                  :allow-empty="false"
                  @blur="save"
                  @keydown.enter="save"
                />
                <span>{{ t('songRules.songs') }}</span>
              </span>
            </FormRow>
            <FormRow :label="t('songRules.sameSong')" input-id="sr-same" end>
              <span class="unit-field">
                <InputNumber
                  v-model="form.rules.same_song_days"
                  input-id="sr-same"
                  :min="0"
                  :max="limits.songs.daysMax"
                  :max-fraction-digits="0"
                  :use-grouping="false"
                  :allow-empty="false"
                  @blur="save"
                  @keydown.enter="save"
                />
                <span>{{ t('songRules.days') }}</span>
              </span>
            </FormRow>
            <FormRow :label="t('songRules.blocked')" label-id="sr-blocked-label" end>
              <Button
                :label="t('songRules.blockedCount', { n: form.rules.blocked.length })"
                severity="secondary"
                aria-haspopup="dialog"
                aria-describedby="sr-blocked-label"
                @click="openBlocked"
              />
            </FormRow>
            <FormRow v-if="categories.length" :label="t('songRules.open')" label-id="sr-open" top>
              <div class="open-categories">
              <ShownList :items="categories" whole skip no-search :label="t('songRules.open')" :text="(c) => c.name">
              <template #default="{ items: shownCategories }">
              <CategoryChips :categories="shownCategories" aria-labelledby="sr-open" @toggle="toggleCategory" />
              </template>
              </ShownList>
              </div>
            </FormRow>
            <FormRow v-for="key in REWARDS" :key="key" :label="t(`songRules.${key}`)" :label-id="`sr-${key}`" end>
              <span class="reward">
                <!-- On the row's own line, so picking a reward moves nothing; it leads to where the reward is taken over. -->
                <RouterLink v-if="rewardHint(form.rules[key])" class="no-refund" to="/rewards" :title="t(rewardHint(form.rules[key])!)">
                  <i class="pi pi-exclamation-triangle" aria-hidden="true"></i><span class="words">{{ t('songRules.noRefund') }}</span>
                </RouterLink>
                <span v-if="rewardHint(form.rules[key])" :id="`sr-${key}-hint`" class="sr-only">{{ t(rewardHint(form.rules[key])!) }}</span>
                <Select
                  :model-value="form.rules[key] ?? NONE"
                  :options="rewardOptions(key)"
                  :filter="rewardOptions(key).length > 15"
                  reset-filter-on-hide
                  option-label="label"
                  option-value="value"
                  :aria-labelledby="`sr-${key}`"
                  :pt="{ label: { 'aria-describedby': rewardHint(form.rules[key]) ? `sr-${key}-hint` : undefined } }"
                  @update:model-value="(v: string) => pickReward(key, v)"
                />
              </span>
            </FormRow>
            <FormRow :label="t('songRules.randomCooldown')" input-id="sr-random" end>
              <span class="unit-field">
                <InputNumber
                  v-model="form.rules.random_days"
                  input-id="sr-random"
                  :min="0"
                  :max="limits.songs.daysMax"
                  :max-fraction-digits="0"
                  :use-grouping="false"
                  :allow-empty="false"
                  @blur="save"
                  @keydown.enter="save"
                />
                <span>{{ t('songRules.days') }}</span>
              </span>
            </FormRow>
            <FormRow :label="t('songRules.favorOld')" label-id="sr-old" end>
              <ToggleSwitch v-model="form.rules.favor_old" aria-labelledby="sr-old" @update:model-value="save" />
            </FormRow>
            <FormRow :label="t('songRules.hint')" label-id="sr-hint" end>
              <ToggleSwitch v-model="form.rules.hints" aria-labelledby="sr-hint" :pt="{ input: { 'aria-describedby': 'sr-hint-preview' } }" @update:model-value="save" />
              <template #hint>
                <span id="sr-hint-preview" class="hint-pop" data-hint-preview>
                  <i class="pi pi-music" aria-hidden="true"></i>{{ hintText(overlayText, { title: overlayText('songRules.hintSample'), days: 3 }) }}
                </span>
              </template>
            </FormRow>
          </FormPanel>
        </TabPanel>
        <TabPanel value="replies">
          <FormPanel>
            <!-- One bar for the card: it inserts into the reply focused last. -->
            <BotVarBar class="bar" :field="`sr-reply-${lastReply}`" :vars="SONG_REPLY_VARS" :usable="REPLIES[lastReply]" />
            <FormRow v-for="(_, key) in REPLIES" :key="key" :label="t(`songRules.reply.${key}`)" :input-id="`sr-reply-${key}`">
              <VarBlocks class="wide" :value="form.replies[key]" :known="knows(REPLIES[key], false)">
                <InputText
                  :id="`sr-reply-${key}`"
                  v-model="form.replies[key]"
                  :maxlength="limits.chat.messageMax"
                  autocomplete="off"
                  @focus="lastReply = key"
                  @blur="save"
                  @keydown.enter="save"
                />
              </VarBlocks>
            </FormRow>
            <template #foot>
              <p class="muted">{{ t('songRules.emptyReply') }}</p>
            </template>
          </FormPanel>
        </TabPanel>
      </TabPanels>
    </Tabs>
    <AppDialog ref="blockedDialog" class="sheet blocked-dialog" aria-labelledby="blocked-title" @close="blockedOpen = false">
      <template v-if="blockedOpen && form">
        <h2 id="blocked-title">{{ t('songRules.blocked') }}</h2>
        <form class="add-name" @submit.prevent="block">
          <ViewerInput v-model="name" input-id="sr-blocked" :without="form.rules.blocked" :placeholder="t('songRules.blockPlaceholder')" :aria-label="t('songRules.blockPlaceholder')" @pick="block" />
          <Button :label="t('songRules.block')" icon="pi pi-plus" type="submit" severity="secondary" />
        </form>
        <!-- The latest first: a name just added is in sight. -->
        <ShownList v-if="form.rules.blocked.length" unpin :items="[...form.rules.blocked].reverse()" :label="t('songRules.searchBlocked')" :text="(n) => n">
          <template #default="{ items: names }">
            <ul class="names">
              <li v-for="n in names" :key="n" tabindex="-1">
                <span>{{ n }}</span>
                <Button icon="pi pi-times" text :aria-label="t('songRules.unblock', { name: n })" @click="unblock($event, n)" />
              </li>
            </ul>
          </template>
        </ShownList>
        <!-- Not the name field: its suggestions would cover the list as it opens. -->
        <div class="buttons sheet-actions">
          <Button :label="t('songList.done')" autofocus @click="blockedDialog?.close()" />
        </div>
      </template>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import Tab from 'openvue/tab'
import TabList from 'openvue/tablist'
import TabPanel from 'openvue/tabpanel'
import TabPanels from 'openvue/tabpanels'
import Tabs from 'openvue/tabs'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { nextTick, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage, i18n } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import AppDialog from './AppDialog.vue'
import BotVarBar from './BotVarBar.vue'
import { type BotVar, SONG_REPLY_VARS } from './botVars'
import CategoryChips from './CategoryChips.vue'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import { hintText } from '../overlay/songs/hint'
import FullPage from './FullPage.vue'
import LoadFailed from './LoadFailed.vue'
import { keepFocus, nextRow, secondPress } from './page'
import ShownList from './ShownList.vue'
import { errorToast } from './toasts'
import ViewerInput from './ViewerInput.vue'
import VarBlocks from './VarBlocks.vue'
import { knows } from './varBlocks'
import limits from '../api/limits.json'

type Body = Schemas['SongRulesBody']
type Category = Schemas['CategoryView']
// The replies, each with what the Host can fill in there: the rest would come out empty.
const REPLIES = {
  queued: ['user', 'title', 'artist', 'position', 'words'],
  random_queued: ['user', 'title', 'artist', 'position'],
  random_none: ['user'],
  review: ['user', 'words'],
  not_found: ['user', 'words'],
  several: ['user', 'words'],
  not_open: ['user', 'title', 'artist', 'words'],
  already_queued: ['user', 'title', 'artist', 'words'],
  full: ['user', 'title', 'artist', 'words'],
  too_many: ['user', 'words'],
  cooldown: ['user', 'title', 'artist', 'words', 'days'],
  blocked: ['user', 'words'],
} as const satisfies Record<string, readonly BotVar[]>
const lastReply = ref<keyof typeof REPLIES>('queued')
const REWARDS = ['reward_id', 'random_reward_id'] as const

const { t } = useI18n()
// The hint's preview shows what viewers see: overlays stay in zh-TW whatever this window's language is.
const overlayText = (key: string, values: Record<string, unknown> = {}) => i18n.global.t(key, values, { locale: 'zh-TW' })
const section = ref<string | number>('rules')
const toast = useToast()
const form = ref<Body>()
const loadFailed = ref('')
const categories = shallowRef<Category[]>([])
const rewards = shallowRef<Schemas['ChannelReward'][]>([])
const name = ref('')
const blockedOpen = ref(false)
const blockedDialog = ref<InstanceType<typeof AppDialog>>()
async function openBlocked() {
  blockedOpen.value = true
  await nextTick()
  blockedDialog.value?.open()
}
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

// No reward: not null, which OpenVue's Select shows as nothing picked; the Host takes null for it.
const NONE = 'none'
function pickReward(key: (typeof REWARDS)[number], v: string) {
  form.value!.rules[key] = v === NONE ? null : v
  save()
}

// The other song reward is left out (one reward does one thing); the saved one stays listed (by its ID) when Twitch
// cannot list the channel's rewards or it was deleted.
function rewardOptions(key: (typeof REWARDS)[number]) {
  const other = form.value?.rules[key === 'reward_id' ? 'random_reward_id' : 'reward_id']
  const saved = form.value?.rules[key]
  const options = [
    { value: NONE, label: t('songRules.noReward') },
    ...rewards.value.filter((r) => r.id !== other).map((r) => ({ value: r.id, label: r.title })),
  ]
  if (saved && !rewards.value.some((r) => r.id === saved)) options.push({ value: saved, label: saved })
  return options
}

// Twitch lets only the toolkit's own rewards be refunded, and only while the redemption still waits in its queue.
function rewardHint(id: string | null | undefined) {
  const reward = rewards.value.find((r) => r.id === id)
  if (reward && !reward.manageable) return 'songRules.notOurs'
  return reward?.skip_queue ? 'songRules.skipsQueue' : undefined
}

async function load() {
  form.value = await api(client.GET('/api/admin/song-rules'))
}

// Saves (and category switches) run one at a time, each rules save with the whole form as it is then.
let queue: Promise<unknown> = Promise.resolve()
let waiting = 0
function save() {
  waiting++
  queue = queue.then(async () => {
    waiting--
    if (!form.value) return
    const sent = form.value.rules.blocked
    try {
      const saved = await api(client.PUT('/api/admin/song-rules', { body: form.value }))
      // The Host trims and dedupes the names; the rest comes back as sent. Names changed meanwhile stay, for the
      // save already queued behind this one.
      if (form.value.rules.blocked === sent) form.value.rules.blocked = saved.rules.blocked
    } catch (e) {
      toast.add(errorToast(message(e)))
      // A save queued behind this one carries the changes made since; reading the saved rules now would drop them.
      if (!waiting) await load().catch(() => {})
    }
  })
  return queue
}

function block() {
  const typed = name.value.trim()
  if (!typed || !form.value) return
  name.value = ''
  // The Host keeps each name once, ignoring case and a leading @.
  const same = (n: string) => n.replace(/^@/, '').trim().toLowerCase()
  if (form.value.rules.blocked.some((b) => same(b) === same(typed))) return
  form.value.rules.blocked = [...form.value.rules.blocked, typed]
  void save()
}

function unblock(e: MouseEvent, n: string) {
  if (!form.value || secondPress(e)) return
  const next = nextRow('.names li', (e.currentTarget as HTMLElement).closest('li'))
  form.value.rules.blocked = form.value.rules.blocked.filter((b) => b !== n)
  void save()
  void keepFocus(() => next() ?? document.getElementById('sr-blocked'))
}

// In the save queue, so two quick switches are read back in order.
function toggleCategory(c: Category) {
  queue = queue.then(async () => {
    try {
      await api(client.PUT('/api/admin/song-list/categories/{id}', { params: { path: { id: c.id } }, body: { name: c.name, requestable: !c.requestable } }))
    } catch (e) {
      toast.add(errorToast(message(e)))
    }
    categories.value = (await api(client.GET('/api/admin/song-list')).catch(() => ({ categories: categories.value }))).categories
  })
  return queue
}

/** Everything the page shows; the rules it cannot do without. */
function retry() {
  api(client.GET('/api/admin/song-list')).then(
    (list) => (categories.value = list.categories),
    () => {},
  )
  // Without the scope to read them, only the saved IDs show.
  api(client.GET('/api/admin/rewards')).then(
    (list) => (rewards.value = list),
    () => {},
  )
  return load().then(
    () => (loadFailed.value = ''),
    (e: unknown) => (loadFailed.value = message(e)),
  )
}
void retry()
</script>

<style scoped>
/* A narrow panel: the label goes over its field; switch rows keep one line. */
@container (max-width: 34rem) {
  .song-rules :deep(.form-row.end:not(:has(.p-toggleswitch))) {
    grid-template-columns: minmax(0, 1fr);
  }

  .song-rules :deep(.form-row.end:not(:has(.p-toggleswitch)) .field) {
    justify-self: start;
  }
}

.song-rules {
  /* Every unit is one character (首, 天): the number boxes end close to the switches and choices. */
  --unit-w: 1em;
}

.reward {
  display: flex;
  gap: 0.75rem;
  align-items: center;
  justify-content: flex-end;
}

/* The same width whatever is picked. */
.reward .p-select {
  flex: none;
  width: 14rem;
}

.no-refund {
  display: inline-flex;
  gap: 0.375rem;
  align-items: center;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

/* A narrow row has room for the sign only; it still says it all to a screen reader and on hover. */
@container view (max-width: 40rem) {
  .reward {
    gap: 0.5rem;
  }

  .reward .p-select {
    width: 9rem;
  }

  .no-refund .words {
    position: absolute;
    overflow: hidden;
    width: 1px;
    height: 1px;
    clip-path: inset(50%);
  }
}

.blocked-dialog {
  width: min(28rem, calc(100vw - 2rem));
}

.blocked-dialog[open] {
  display: flex;
  flex-direction: column;
}

.blocked-dialog .sheet-actions {
  margin-top: auto;
}

.names {
  display: grid;
  gap: 0;
  margin: 0 0 1rem;
  padding: 0;
  list-style: none;
}

.names li {
  display: flex;
  gap: 0.5rem;
  align-items: center;
  justify-content: space-between;
}

.names li + li {
  border-top: 1px solid var(--p-surface-800);
}

.names li > span {
  min-width: 0;
  overflow-wrap: anywhere;
}

.add-name {
  display: flex;
  flex-direction: row;
  gap: 0.5rem;
  align-items: center;
  margin-bottom: 0.75rem;
}

.add-name > :first-child {
  flex: 1;
  min-width: 0;
}

.open-categories {
  min-width: 0;
}

.open-categories :deep(.skip-list) {
  margin: 0 0 0.375rem;
}

/* Twelve replies: the bar stays in reach of the last one. */
.bar {
  position: sticky;
  z-index: 1;
  top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px));
  margin: 0;
  padding-block: 0.75rem;
  border-bottom: 1px solid var(--p-surface-800);
  background: var(--p-surface-900);
}

/* As the song overlay shows it. */
.hint-pop {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.375rem 0.75rem;
  border-radius: 999px;
  background: rgb(0 0 0 / 70%);
  color: #fff;
  font-size: 0.8125rem;
}

.muted {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
