<template>
  <!-- 聊天過濾, two pages of one component: the rules (that delete, time out or ban, who is exempt, a link to Twitch
       AutoMod) and the record of what was done (docs/modules/chat-filter.md). -->
  <FullPage>
    <template #under-title>
      <template v-if="record">
        <RouterLink v-if="part === 'rules'" class="title-link" to="/chat-filter-log">{{ t('chatFilter.handledToday', { n: record.today }) }} <i class="pi pi-arrow-right" aria-hidden="true"></i></RouterLink>
        <span v-else class="title-note">{{ t('chatFilter.handledToday', { n: record.today }) }}</span>
      </template>
    </template>
    <LoadFailed v-if="part === 'rules' && loadFailed" :message="loadFailed" @retry="retry" />
    <div v-else-if="part === 'rules' && s" class="chat-filter">
      <div class="split">
        <FormPanel top :heading="t('chatFilter.rules')">
          <div v-for="r in RULES" :key="r" class="cf-row" :data-rule="r">
            <div class="cf-name">
              <label :for="`cf-${r}`">{{ t(`chatFilter.rule.${r}.name`) }}</label>
              <i18n-t :keypath="r === 'terms' ? 'chatFilter.termsCount' : `chatFilter.rule.${r}.hint`" tag="small" scope="global" :plural="r === 'terms' ? s.blocked_terms.length : undefined" class="limits">
                <template #n>{{ s.blocked_terms.length }}</template>
                <template v-for="limit in LIMITS[r]" :key="limit.key" #[limit.key]>
                  <InputNumber
                    :model-value="valueOf(r, limit.key)"
                    :min="limit.min"
                    :max="limit.max"
                    :max-fraction-digits="0"
                    :use-grouping="false"
                    :allow-empty="false"
                    input-class="num-input"
                    :aria-label="t(`chatFilter.limits.${r}.${limit.key}`)"
                    @update:model-value="setValue(r, limit.key, $event)"
                    @blur="save"
                    @keydown.enter="save"
                  />
                </template>
              </i18n-t>
            </div>
            <span class="action">
              <Select v-model="s[r].action" :input-id="`cf-action-${r}`" :options="ACTIONS" :option-label="(a: string) => t(`chatFilter.actions.${a}`)" :aria-label="t('chatFilter.actionFor', { name: t(`chatFilter.rule.${r}.name`) })" @update:model-value="save" />
              <span v-if="s[r].action === 'timeout'" class="dur">
                <NumberBox
                  :model-value="durationOf(r)"
                  :input-id="`cf-length-${r}`"
                  :min="1"
                  :max-fraction-digits="0"
                  :use-grouping="false"
                  :allow-empty="false"
                  input-class="num-input"
                  :aria-label="t('chatFilter.duration', { name: t(`chatFilter.rule.${r}.name`) })"
                  @update:model-value="setTimeoutSeconds(r, $event * SECONDS[units[r]])"
                  @blur="save"
                  @keydown.enter="save"
                />
                <Select :model-value="units[r]" :options="UNITS" :option-label="(u: string) => t(`chatFilter.units.${u}`)" :aria-label="t('chatFilter.unit', { name: t(`chatFilter.rule.${r}.name`) })" @update:model-value="setUnit(r, $event)" />
              </span>
            </span>
            <ToggleSwitch v-model="s[r].enabled" :input-id="`cf-${r}`" :aria-label="t('chatFilter.enabled', { name: t(`chatFilter.rule.${r}.name`) })" @update:model-value="save" />
          </div>
          <div class="cf-row">
            <div class="cf-name">
              <span>{{ t('chatFilter.exempt') }}</span>
              <small>{{ exemptSummary }}</small>
            </div>
            <Button class="end" :label="t('chatFilter.change')" text size="small" :disabled="!groups" @click="editExempt" />
          </div>
          <div class="cf-row">
            <div class="cf-name">
              <span>{{ t('chatFilter.automod') }}</span>
              <small>{{ t('chatFilter.automodWhere') }}</small>
            </div>
            <Button class="end" :label="t('chatFilter.open')" icon="pi pi-external-link" text size="small" :disabled="!login" @click="openAutomod" />
          </div>
        </FormPanel>

        <!-- One card, a tab per list; beside the rules it is as tall as they are and its rows scroll inside. -->
        <div class="side">
          <Tabs v-model:value="listTab" class="tbl-wrap lists">
            <TabList>
              <Tab v-for="list in lists" :key="list.id" :value="list.id">{{ t(`chatFilter.${list.id}`) }}</Tab>
            </TabList>
            <TabPanels>
              <TabPanel v-for="list in lists" :key="list.id" :value="list.id">
                <ShownList :ref="(c) => (shownLists[list.id] = c as Revealer)" unpin :items="sorted(list)" head-class="tbl-top" :label="t(`chatFilter.search.${list.id}`)" :text="(item) => item">
                  <template #default="{ items: rows }">
                    <!-- Above the rows: adding does not mean going past them first. -->
                    <form class="cf-add" @submit.prevent="add(list)">
                      <InputText v-model="list.typed" :placeholder="t(list.hint)" :aria-label="t(list.label)" :data-add="list.id" autocomplete="off" @paste="pasted(list, $event)" />
                      <Button type="submit" :label="t('chatFilter.addUrlButton')" icon="pi pi-plus" severity="secondary" />
                    </form>
                    <!-- A narrow list has no column heading to sort by. -->
                    <TablePager class="list-sort" :page="0" :size="rows.length" :total="rows.length" :sizes="[rows.length]" :sort="sortOf(list)" :columns="sortColumns(list)" @sort="(next) => (sorts[list.id] = next)" />
                    <div v-if="s[list.field].length" class="list-box" :data-list="list.id">
                      <table class="fixed-cols table">
                        <thead>
                          <tr>
                            <th scope="col" class="tick">
                              <Checkbox
                                binary
                                :model-value="selections[list.id].all.value"
                                :indeterminate="!selections[list.id].all.value && selections[list.id].picked.value.length > 0"
                                :aria-label="t('bulk.all')"
                                data-select-all
                                @update:model-value="selections[list.id].setAll"
                              />
                            </th>
                            <SortTh column="item" :sort="sortOf(list)" @sort="(next) => pressed(list, next)">{{ t(`chatFilter.column.${list.id}`) }}</SortTh>
                            <th scope="col" class="w-remove"><span class="sr-only">{{ t('chatFilter.remove') }}</span></th>
                          </tr>
                        </thead>
                        <tbody>
                          <tr v-for="item in rows" :key="item" :data-item="item" tabindex="-1">
                            <td class="tick">
                              <Checkbox binary :model-value="selections[list.id].has(item)" :aria-label="t('bulk.row', { name: item })" @update:model-value="(on: boolean) => selections[list.id].toggle(item, on)" />
                            </td>
                            <td class="item">{{ item }}</td>
                            <td class="end">
                              <Button icon="pi pi-times" text rounded size="small" :aria-label="t('chatFilter.removeItem', { item })" @click="secondPress($event) || remove(list, item, $event)" />
                            </td>
                          </tr>
                        </tbody>
                      </table>
                    </div>
                    <p v-else class="empty-cell">{{ t(list.empty) }}</p>
                    <BulkBar
                      :count="selections[list.id].picked.value.length"
                      :ticks="selections[list.id].ticks.value"
                      :away="selections[list.id].away.value"
                      :all="selections[list.id].all.value"
                      @all="selections[list.id].setAll(true)"
                      @clear="clearPicks(list)"
                      @delete="removePicked(list)"
                    />
                    <p v-if="list.note" class="note below">{{ t(list.note) }}</p>
                  </template>
                </ShownList>
              </TabPanel>
            </TabPanels>
          </Tabs>
        </div>
      </div>
    </div>

    <!-- What was handled is its own page: the rules are set once, the record is read, and undone, while live. -->
    <div v-else-if="part === 'log'" class="chat-filter">
      <div class="log">
        <h2 id="cf-recent" class="sr-only">{{ t('chatFilter.recent') }}</h2>
        <p v-if="record?.failed_writes" role="alert" class="banner error page">
          <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
          <span>{{ t('chatFilter.writeFailed', { n: record.failed_writes }) }}</span>
        </p>
        <section class="tbl-wrap" aria-labelledby="cf-recent">
          <LoadFailed v-if="recordFailed" class="empty-cell" :message="recordFailed" @retry="loadRecord" />
          <ShownList v-else-if="record?.items.length" v-slot="{ items: rows }" :items="record.items" head-class="tbl-top" :label="t('chatFilter.search.recent')" :text="(row) => `${row.user_name} ${row.message}`">
          <table class="fixed-cols act-beside table">
            <thead>
              <tr>
                <th scope="col">{{ t('chatFilter.time') }}</th>
                <th scope="col">{{ t('chatFilter.viewer') }}</th>
                <th scope="col">{{ t('chatFilter.message') }}</th>
                <th scope="col">{{ t('chatFilter.ruleColumn') }}</th>
                <th scope="col">{{ t('chatFilter.actionColumn') }}</th>
                <th scope="col"><span class="sr-only">{{ t('chatFilter.revoke') }}</span></th>
              </tr>
            </thead>
            <tbody>
              <tr v-for="row in rows" :key="row.id">
                <td :data-label="t('chatFilter.time')" class="muted">{{ formatDayClock(row.at) }}</td>
                <td :data-label="t('chatFilter.viewer')" class="to-end" :title="row.user_name">{{ row.user_name }}</td>
                <td class="msg" :data-label="t('chatFilter.message')" :title="row.message"><span v-focus-if-clipped class="clamp">{{ row.message }}</span></td>
                <td :data-label="t('chatFilter.ruleColumn')">{{ t(`chatFilter.rule.${row.rule}.name`) }}</td>
                <td :data-label="t('chatFilter.actionColumn')">
                  {{ actionText(row) }} <span v-if="row.failed" class="failed">{{ t('chatFilter.failed') }}</span>
                </td>
                <td class="end" tabindex="-1">
                  <span v-if="row.undone" class="muted">{{ t('chatFilter.undone') }}</span>
                  <span v-else-if="newer.has(row.id)" class="muted">{{ t('chatFilter.newer') }}</span>
                  <Button
                    v-else-if="row.action !== 'delete' && !row.failed"
                    :label="t('chatFilter.revoke')"
                    :aria-label="t('chatFilter.revokeLabel', { name: row.user_name, action: t(`chatFilter.short.${row.action}`) })"
                    :title="t('chatFilter.revokeLabel', { name: row.user_name, action: t(`chatFilter.short.${row.action}`) })"
                    :loading="undoing.has(row.id)"
                    text
                    size="small"
                    @click="undo(row, $event)"
                  />
                </td>
              </tr>
            </tbody>
          </table>
          </ShownList>
          <div v-else-if="record" class="empty"><i class="pi pi-shield" aria-hidden="true"></i><b>{{ t('chatFilter.noRecent') }}</b></div>
        </section>
      </div>
    </div>

    <AppDialog ref="exemptDialog" class="sheet" aria-labelledby="cf-exempt-title">
      <h2 id="cf-exempt-title">{{ t('chatFilter.exempt') }}</h2>
      <div class="pick-head">
        <InputText v-if="draft.length > 15" :model-value="pickFilter" type="search" autocomplete="off" :placeholder="t('viewers.pickSearch')" :aria-label="t('viewers.pickSearch')" @update:model-value="(v) => (pickFilter = v ?? '')" />
        <span role="status">{{ t('chatFilter.picked', { n: draft.filter((p) => p.on && !p.fixed).length }) }}</span>
      </div>
      <div class="picks">
        <span v-for="(p, i) in draft" v-show="matches(p.name)" :key="p.id" class="pick">
          <Checkbox v-model="p.on" binary :input-id="`cf-pick-${i}`" :disabled="p.fixed" />
          <label :for="`cf-pick-${i}`">{{ p.name }}</label>
        </span>
      </div>
      <div class="buttons sheet-actions">
        <Button :label="t('features.cancel')" text @click="exemptDialog?.close()" />
        <Button :label="t('chatFilter.save')" @click="saveExempt" />
      </div>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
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
import { computed, nextTick, reactive, ref, shallowReactive, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import BulkBar from './BulkBar.vue'
import LoadFailed from './LoadFailed.vue'
import ShownList from './ShownList.vue'
import SortTh from './SortTh.vue'
import TablePager from './TablePager.vue'
import { api, ApiError, client, type Schemas } from './api'
import limits from '../api/limits.json'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { changedSince } from './changedSince'
import FormPanel from './FormPanel.vue'
import FullPage from './FullPage.vue'
import NumberBox from './NumberBox.vue'
import { useLiveEvents } from './liveState'
import { twitchOverview } from './status'
import type { SortColumn, TableSort } from './tableSort'
import { errorToast, infoToast, successToast } from './toasts'
import { formatDayClock, formatList } from '../format'
import { WS_RETRY_MS } from '../overlay/socket'
import { currentLanguage } from './language'
import { latestOnly } from './latest'
import { keepFocus, nextRow, secondPress } from './page'
import { pastedItems } from './pastedItems'
import { useRowSelection } from './rowSelection'

type Settings = Schemas['ChatFilterSettings']

const RULES = ['terms', 'links', 'repeats', 'emotes', 'caps', 'chars'] as const
type Rule = (typeof RULES)[number]
const ACTIONS = ['delete', 'timeout', 'ban']
type Unit = 's' | 'm' | 'h' | 'd'
const UNITS: Unit[] = ['s', 'm', 'h', 'd']
const SECONDS: Record<Unit, number> = { s: 1, m: 60, h: 3600, d: 86400 }
const MAX_TIMEOUT = limits.chatFilter.timeoutMaxSeconds
const MAX_TIMEOUT_DAYS = MAX_TIMEOUT / SECONDS.d
const LIMITS: Record<Rule, { key: string; min: number; max: number }[]> = {
  terms: [],
  links: [],
  repeats: [
    { key: 'seconds', min: limits.chatFilter.repeatsSecondsMin, max: limits.chatFilter.repeatsSecondsMax },
    { key: 'times', min: limits.chatFilter.repeatsTimesMin, max: limits.chatFilter.repeatsTimesMax },
  ],
  emotes: [{ key: 'count', min: limits.chatFilter.emotesCountMin, max: limits.chatFilter.emotesCountMax }],
  caps: [{ key: 'count', min: limits.chatFilter.capsCountMin, max: limits.chatFilter.capsCountMax }],
  chars: [{ key: 'count', min: limits.chatFilter.charsCountMin, max: limits.chatFilter.charsCountMax }],
}

// The rules (/chat-filter) or what was handled (/chat-filter-log). One instance serves both, so both read everything.
withDefaults(defineProps<{ part?: 'rules' | 'log' }>(), { part: 'rules' })
const { t } = useI18n()
const toast = useToast()
const s = ref<Settings>()
const loadFailed = ref('')
/** What the Host holds, to leave an untouched field alone. */
let kept = ''

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

/** The largest unit that says `seconds` exactly. */
const unitOf = (seconds: number): Unit => (['d', 'h', 'm'] as const).find((u) => seconds % SECONDS[u] === 0) ?? 's'
// The unit each duration is shown in: the one picked, while it still says the length exactly.
const units = reactive({} as Record<Rule, Unit>)
function keep(next: Settings) {
  for (const r of RULES) {
    const seconds = next[r].timeout_seconds
    if (!units[r] || seconds % SECONDS[units[r]]) units[r] = unitOf(seconds)
  }
  s.value = next
  kept = JSON.stringify(next)
}
const load = latestOnly(() => api(client.GET('/api/admin/chat-filter')), keep)

/** Writes go one at a time, so an older answer never lands on a newer change. */
let writing: Promise<unknown> = Promise.resolve()

/** Saves the draft with `change` on top; a refusal says why and shows what is saved again. */
function put(change: (now: Settings) => Partial<Settings> = () => ({})): Promise<boolean> {
  const done = writing.then(async () => {
    const changed = change(s.value!)
    const sent = JSON.stringify(s.value)
    const fields = Object.keys(changed) as (keyof Settings)[]
    if (!fields.length && sent === kept) return true
    try {
      const next = await api(client.PUT('/api/admin/chat-filter', { body: { ...(JSON.parse(sent) as Settings), ...changed } }))
      if (JSON.stringify(s.value) === sent) keep(next)
      else {
        // Edited while this was on its way: the draft stays, and its own write follows.
        Object.assign(s.value!, Object.fromEntries(fields.map((f) => [f, next[f]])))
        kept = JSON.stringify(next)
      }
      return true
    } catch (e) {
      toast.add(errorToast(message(e)))
      const now = await api(client.GET('/api/admin/chat-filter')).catch(() => undefined)
      if (now) {
        // What was changed since stays, for its own write; the rest shows what is saved.
        keep({ ...now, ...changedSince(JSON.parse(sent) as Settings, s.value!) })
        kept = JSON.stringify(now)
      }
      return false
    }
  })
  writing = done
  return done
}

async function save() {
  // A number field settles its value just after it says it was left.
  await nextTick()
  if (s.value) await put()
}

const valueOf = (r: Rule, key: string) => (s.value![r] as unknown as Record<string, number>)[key]
function setValue(r: Rule, key: string, value: number | null) {
  if (value !== null) (s.value![r] as unknown as Record<string, number>)[key] = value
}

const durationOf = (r: Rule) => s.value![r].timeout_seconds / SECONDS[units[r]]
function setTimeoutSeconds(r: Rule, seconds: number) {
  s.value![r].timeout_seconds = Math.min(seconds, MAX_TIMEOUT)
  if (seconds > MAX_TIMEOUT) toast.add(infoToast(t('chatFilter.longest', { n: MAX_TIMEOUT_DAYS })))
}
// The number stays and the unit changes what it means.
function setUnit(r: Rule, unit: Unit) {
  const n = durationOf(r)
  units[r] = unit
  setTimeoutSeconds(r, n * SECONDS[unit])
  void save()
}

// 不受影響的人: the broadcaster, mods and the bot account always; the others, custom groups included, as ticked.
const groups = ref<Schemas['ViewerGroup'][]>()
const fixedWho = computed(() => {
  // Known while the bot account is signed in or waits to be signed in again.
  const bot = twitchOverview.value?.bot_account
  return [t('chatFilter.broadcaster'), t('chatFilter.mods'), ...(bot && 'login' in bot && bot.login ? [t('chatFilter.bot', { name: bot.login })] : [])]
})
/** What can be ticked, with what is saved. */
const choices = computed(() => {
  const exempt = s.value!.exempt
  return [
    { id: 'vips', name: t('chatFilter.vip'), on: exempt.vips },
    { id: 'subscribers', name: t('chatFilter.subscriber'), on: exempt.subscribers },
    ...(groups.value ?? []).map((g) => ({ id: g.id, name: g.name, on: exempt.groups.includes(g.id) })),
  ]
})
const exemptSummary = computed(() => formatList([...fixedWho.value, ...choices.value.filter((c) => c.on).map((c) => c.name)]))
const exemptDialog = ref<InstanceType<typeof AppDialog>>()
// Hidden, not left out: the ticks and their ids stay with their rows.
const pickFilter = ref('')
const matches = (name: string) => name.toLowerCase().includes(pickFilter.value.trim().toLowerCase())
const draft = ref<{ id: string; name: string; on: boolean; fixed?: boolean }[]>([])
function editExempt() {
  pickFilter.value = ''
  draft.value = [{ id: 'always', name: formatList(fixedWho.value), on: true, fixed: true }, ...choices.value]
  exemptDialog.value!.open()
}
async function saveExempt() {
  const [, vips, subscribers, ...ticked] = draft.value
  const exempt = { vips: vips!.on, subscribers: subscribers!.on, groups: ticked.filter((g) => g.on).map((g) => g.id) }
  const same = exemptDialog.value!.session()
  if (!(await put(() => ({ exempt })))) return
  if (same()) exemptDialog.value?.close()
  toast.add(successToast(t('chatFilter.exemptSaved')))
}

// Twitch AutoMod is set in the broadcaster's own dashboard.
const login = computed(() => {
  const status = twitchOverview.value?.status
  return status?.state === 'signed_in' ? status.login : undefined
})
async function openAutomod() {
  try {
    await invoke('open_twitch_automod', { login: login.value })
  } catch (code) {
    toast.add(errorToast(errorMessage(String(code))))
  }
}

// 最近處理紀錄
type Row = Schemas['ChatFilterActionView']
const record = ref<Schemas['ChatFilterActions']>()
const recordFailed = ref('')
const undoing = reactive(new Set<string>())
/** Rows Twitch holds a later timeout or ban for. */
const newer = reactive(new Set<string>())
let reads = 0

async function loadRecord() {
  const read = ++reads
  const since = new Date(new Date().setHours(0, 0, 0, 0)).toISOString()
  try {
    const next = await api(client.GET('/api/admin/chat-filter/actions', { params: { query: { since } } }))
    if (read !== reads) return
    record.value = next
    recordFailed.value = ''
  } catch (e) {
    if (read === reads) recordFailed.value = message(e)
  }
}

function actionText(row: Row) {
  if (row.action !== 'timeout' || !row.timeout_seconds) return t(`chatFilter.short.${row.action}`)
  const unit = unitOf(row.timeout_seconds)
  return t('chatFilter.timeoutFor', { action: t('chatFilter.actions.timeout'), n: row.timeout_seconds / SECONDS[unit], unit: t(`chatFilter.units.${unit}`) })
}

async function undo(row: Row, event: Event) {
  if (undoing.has(row.id)) return
  const cell = (event.target as HTMLElement).closest('td')!
  undoing.add(row.id)
  try {
    await api(client.POST('/api/admin/chat-filter/actions/{id}/undo', { params: { path: { id: row.id } } }))
    toast.add(successToast(t('chatFilter.unblocked', { name: row.user_name, action: t(`chatFilter.short.${row.action}`) })))
    await loadRecord()
    cell.focus()
  } catch (e) {
    if (e instanceof ApiError && e.code === 'chat_filter.newer_action') newer.add(row.id)
    toast.add(errorToast(message(e)))
  } finally {
    undoing.delete(row.id)
  }
}

// A message cut off by the two-line clamp takes a Tab stop, to be read in full; one shown whole does not.
const clipped = new WeakMap<Element, ResizeObserver>()
const vFocusIfClipped = {
  mounted(el: HTMLElement) {
    const observer = new ResizeObserver(() => {
      // Focused it is shown whole, which is no reason to take the focus from it.
      if (el === document.activeElement) return
      if (el.scrollHeight > el.clientHeight + 1) el.tabIndex = 0
      else el.removeAttribute('tabindex')
    })
    observer.observe(el)
    clipped.set(el, observer)
  },
  unmounted: (el: HTMLElement) => clipped.get(el)?.disconnect(),
}

// The snapshot covers what changed while the socket was down.
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (msg.type === 'chat_filter.changed' || msg.type === 'snapshot') void loadRecord()
})
void loadRecord()

// 封鎖字詞 and 允許的網址: a tab each, a box to add from over a table of rows.
const lists = reactive([
  { id: 'terms' as const, field: 'blocked_terms' as const, typed: '', empty: 'chatFilter.noTerms', hint: 'chatFilter.termHint', label: 'chatFilter.addTerm', note: '', added: 'chatFilter.termAdded', removed: 'chatFilter.termRemoved' },
  { id: 'urls' as const, field: 'allowed_urls' as const, typed: '', empty: 'chatFilter.noUrls', hint: 'chatFilter.urlHint', label: 'chatFilter.addUrl', note: 'chatFilter.urlNote', added: 'chatFilter.urlAdded', removed: 'chatFilter.urlRemoved' },
])
type List = (typeof lists)[number]
type Revealer = { reveal: (match: (item: string) => boolean) => void; shown: string[] } | null
const shownLists = shallowReactive<Record<string, Revealer>>({})
// Another page starts at its first row, not where the last one was scrolled to.
for (const { id } of lists) {
  watch(() => shownLists[id]?.shown[0], () => document.querySelector(`.list-box[data-list="${id}"]`)?.scrollTo?.({ top: 0 }), { flush: 'post' })
}
// Ticked rows of each list, for one delete; a row is known by its text.
const ids = (items: readonly string[] = []) => items.map((id) => ({ id }))
const selectionOf = (list: List) => useRowSelection(() => ids(shownLists[list.id]?.shown), () => ids(s.value?.[list.field]))
const selections = { terms: selectionOf(lists[0]!), urls: selectionOf(lists[1]!) }
// In the order they were added until the column is pressed, then by their text.
const listTab = ref<string | number>(lists[0]!.id)
const sorts = reactive<Record<string, TableSort<'added' | 'item'>>>({})
const sortOf = (list: List): TableSort<'added' | 'item'> => sorts[list.id] ?? { by: 'added', order: 'asc' }
/** The heading's third press goes back to the order they were added in: it has no heading of its own. */
function pressed(list: List, next: TableSort<'added' | 'item'>) {
  const now = sortOf(list)
  if (now.by === 'item' && now.order === 'desc') delete sorts[list.id]
  else sorts[list.id] = next
}
const sortColumns = (list: List): SortColumn<'added' | 'item'>[] => [
  { value: 'added', label: t('chatFilter.column.added'), first: 'asc' },
  { value: 'item', label: t(`chatFilter.column.${list.id}`), first: 'asc' },
]
const byText = new Intl.Collator(currentLanguage(), { numeric: true }).compare
function sorted(list: List) {
  const sort = sortOf(list)
  const rows = sort.by === 'added' ? [...s.value![list.field]] : [...s.value![list.field]].sort(byText)
  return sort.order === 'asc' ? rows : rows.reverse()
}

async function add(to: List) {
  const item = to.typed.trim()
  if (!item || !s.value) return
  let before = 0
  const append = (now: Settings) => {
    before = now[to.field].length
    return { [to.field]: [...now[to.field], item] }
  }
  if (!(await put(append))) return
  if (to.typed.trim() === item) to.typed = ''
  // The Host keeps one of each.
  const added = s.value[to.field].length > before
  toast.add(added ? successToast(t(to.added, { item: s.value[to.field].at(-1) })) : infoToast(t('chatFilter.listed', { item })))
  if (added) await showNewest(to)
}
async function showNewest(to: List) {
  const newest = s.value![to.field].at(-1)!
  shownLists[to.id]?.reveal((x) => x === newest)
  // Sorted or not, it can be anywhere in the box: scrolled into sight.
  await nextTick()
  document.querySelector(`.list-box[data-list="${to.id}"] tr[data-item="${CSS.escape(newest)}"]`)?.scrollIntoView?.({ block: 'nearest' })
}

// A pasted list goes in at once, in one write. The box holds one line, so it is read before the box drops the line
// breaks; one item is pasted into the box as usual.
async function pasted(to: List, event: ClipboardEvent) {
  const { items, bad } = pastedItems(to.id, event.clipboardData?.getData('text') ?? '')
  if (items.length + bad.length < 2) return
  event.preventDefault()
  // What is left out is named: nothing pasted goes missing unsaid.
  if (bad.length) toast.add(errorToast(t('chatFilter.pasteBad', { n: bad.length, items: formatList(bad.slice(0, 5)) })))
  if (!items.length) return
  let before = 0
  const append = (now: Settings) => {
    before = now[to.field].length
    return { [to.field]: [...now[to.field], ...items] }
  }
  if (!(await put(append))) return
  // The Host keeps one of each, so it decides which were new.
  const added = s.value![to.field].length - before
  const listed = items.length - added
  const said = [added ? t('chatFilter.pasteAdded', { n: added }) : '', listed ? t('chatFilter.pasteListed', { n: listed }) : ''].join('')
  toast.add(added ? successToast(said) : infoToast(said))
  if (added) await showNewest(to)
}

const addBox = (from: List) => document.querySelector<HTMLElement>(`[data-add="${from.id}"]`)
async function clearPicks(from: List) {
  selections[from.id].clear()
  // The bar is gone with the ticks.
  await keepFocus(() => addBox(from))
}
async function removePicked(from: List) {
  const gone = new Set(selections[from.id].picked.value)
  if (!(await put((now) => ({ [from.field]: now[from.field].filter((x) => !gone.has(x)) })))) return
  for (const item of gone) selections[from.id].toggle(item, false)
  toast.add(successToast(t('chatFilter.bulkRemoved', { n: gone.size })))
  await keepFocus(() => addBox(from))
}

// Focus goes to the row that took its place, not to its button (the same key would remove it too), else to the card's input.
async function remove(from: List, item: string, event: Event) {
  const button = event.currentTarget as HTMLElement
  const card = button.closest('[role="tabpanel"]')!
  const next = nextRow('[data-item]', button.closest('tr'), card)
  if (!(await put((now) => ({ [from.field]: now[from.field].filter((x) => x !== item) })))) return
  selections[from.id].toggle(item, false)
  toast.add(infoToast(t(from.removed, { item })))
  await keepFocus(() => next() ?? card.querySelector<HTMLElement>('.cf-add input'))
}

const retry = () =>
  load().then(
    () => (loadFailed.value = ''),
    (e: unknown) => (loadFailed.value = message(e)),
  )
void retry()
// Without the groups, 編輯 stays off: saving then would forget the ticked ones.
api(client.GET('/api/admin/viewers/groups'))
  .then((all) => (groups.value = all))
  .catch((e: unknown) => toast.add(errorToast(message(e))))
</script>

<style scoped>
.pick-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem 1rem;
  margin-bottom: 0.75rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* Columns of ticks, as many as fit; a long list of groups scrolls in its own box, under the search. */
.picks {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(12rem, 100%), 1fr));
  gap: 0.5rem 1.5rem;
  max-height: min(24rem, 50vh);
  overflow-y: auto;
  margin: 0 0 0.75rem;
  padding-block: 0.25rem;
}

.pick {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
}

.pick label {
  min-width: 0;
  overflow-wrap: anywhere;
}

.chat-filter {
  display: grid;
  gap: 1rem;
}

.chat-filter .muted,
.chat-filter small,
.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.chat-filter .tbl-wrap {
  margin-top: 0;
}

.split {
  display: grid;
  /* The rules' least width keeps every hint, number boxes and all, on one line; the lists take what is left first. */
  grid-template-columns: minmax(45rem, 1fr) minmax(18rem, 24rem);
  grid-template-areas: 'rules side';
  gap: 1rem;
  align-items: start;
}

.split > :first-child {
  grid-area: rules;
}

.log {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  min-width: 0;
  container: view / inline-size;
}

@container view (max-width: 64rem) {
  .split {
    grid-template-columns: minmax(0, 1fr);
    grid-template-areas: 'rules' 'side';
  }
}

.side {
  grid-area: side;
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  min-width: 0;
}

.failed {
  color: var(--p-red-400);
}

/* Name over its explanation on the left, the action and switch on the right. */
.cf-row {
  display: grid;
  /* The narrowest that still fits beside the lists. */
  grid-template-columns: minmax(10.5rem, 1fr) auto auto;
  align-items: center;
  gap: 0.5rem 1rem;
  padding: 0.75rem 0;
  border-bottom: 1px solid var(--p-content-border-color);
}

/* A rule with number boxes in its hint is taller than one with plain text, so every name keeps the room of the
   tallest (label, gap and a number box) and rows come out the same height. */
.cf-name {
  display: grid;
  align-content: center;
  gap: 0.25rem;
  min-height: 4.25rem;
  min-width: 0;
}

/* A touch screen's number boxes are 44px tall. */
@media (pointer: coarse) {
  .cf-name {
    min-height: 4.5rem;
  }
}

.cf-name label,
.cf-name > span {
  font-weight: 600;
}

.cf-row > .end {
  grid-column: 2 / -1;
  justify-self: end;
}

@media (max-width: 600px) {
  .cf-row > .end {
    grid-column: 1 / -1;
    justify-self: start;
  }
}

/* The line under the title, a link on the rules and plain on the log: the same size on both. */
.title-note {
  min-height: 24px;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.title-link {
  align-self: flex-start;
  min-height: 24px;
  padding: 0;
  border: 0;
  background: none;
  color: var(--p-primary-color);
  font: inherit;
  font-size: 0.875rem;
  text-align: start;
  text-decoration: none;
  cursor: pointer;
}

/* The time, viewer and rule stay on one line, so a page of rows is nearly as tall as the next while the log is paged. */
@container view (min-width: 45rem) {
  .chat-filter .log td {
    white-space: nowrap;
  }

  .chat-filter .log td:nth-child(2) {
    max-width: 10rem;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* The message is what is read here: two lines of it, the rest under the mouse (title) or by focus (a tab or a tap). */
  .chat-filter .log td.msg {
    width: 100%;
    max-width: 0;
  }

  .chat-filter .log .clamp {
    display: -webkit-box;
    overflow: hidden;
    white-space: normal;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
  }

  .chat-filter .log .clamp:focus {
    display: block;
  }
}

@container view (max-width: 45rem) {
  .chat-filter td.msg {
    grid-column: 1 / -1;
  }
}

/* Narrow: the switch stays beside the name, the action goes under both. */
@container view (max-width: 45rem) {
  .cf-row {
    grid-template-columns: minmax(0, 1fr) auto auto;
  }

  .cf-row > .action {
    display: flex;
    flex-wrap: wrap;
    grid-row: 2;
    grid-column: 1 / -1;
  }

  .cf-row > :deep(.p-toggleswitch) {
    grid-row: 1;
    grid-column: 3;
  }
}

.limits {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
}

/* The duration's room is kept on every row, so the action pickers line up. */
.action {
  display: grid;
  grid-template-columns: 11rem 10.25rem;
  align-items: center;
  gap: 0.375rem;
}

.action > .p-select {
  width: 11rem;
}

.dur {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
}

.chat-filter :deep(.num-input) {
  width: 4rem;
}

/* Three-digit page numbers: the page list gives way, so that the next arrow is not left alone on a second line. */
.side :deep(.shown-tools .pager) {
  flex-wrap: nowrap;
  max-width: 100%;
}

.side :deep(.shown-tools .pager > .p-select[data-page-jump]) {
  flex: 0 1 auto;
  width: auto;
  min-width: 0;
}

/* Its table never scrolls sideways (it scrolls down, in .list-box), so the card is no scroll box: a pinned heading would bind
   to the card and sit pushed down over the add form (ShownList's rule for cards without a table). */
.side .tbl-wrap {
  overflow-x: clip;
}

/* In line with the box to add from, above it. */
.lists .list-sort.pager {
  width: auto;
  margin: 0.75rem 1.25rem 0;
}

/* One page of rows, in a box of its own height: a long page scrolls instead of running down the window. */
.list-box {
  max-height: 15rem;
  overflow-y: auto;
  margin: 0.75rem 0 1rem;
  border-top: 1px solid var(--p-content-border-color);
}

/* The tabs are the card's heading: the size of the rules card's. */
.lists :deep(.p-tab) {
  font-size: 1rem;
  font-weight: 600;
}

.lists :deep(.p-tabpanels) {
  padding: 0;
  background: none;
}

/* Inside the panel: the card cuts off what lies outside. */
.lists :deep(.p-tabpanel:focus-visible) {
  outline-offset: -1px;
}

/* Beside the rules the card is as tall as they are and adds no height of its own; the rows fill what is left and scroll. */
@container view (min-width: 64.02rem) {
  .split {
    align-items: stretch;
  }

  .side {
    position: relative;
  }

  .lists {
    position: absolute;
    inset: 0;
    display: flex;
    flex-direction: column;
  }

  .lists :deep(.p-tabpanels),
  .lists :deep(.p-tabpanel) {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-height: 0;
  }

  .list-box {
    flex: 1 1 0;
    min-height: 0;
    max-height: none;
  }
}

/* The column name stays at the top of the box while its rows scroll. */
.list-box .table thead th {
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 0.5rem 0.5rem 0.5rem 1.25rem;
  background: var(--p-surface-900);
  box-shadow: inset 0 -1px 0 var(--p-content-border-color);
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-weight: 600;
}

.list-box .table td {
  padding: 0.25rem 0.5rem 0.25rem 1.25rem;
  overflow-wrap: anywhere;
}

/* The ticks' own narrow column; the text starts close beside it. */
.list-box .table .tick {
  width: 2.5rem;
}
.list-box .table .tick + * {
  padding-left: 0.25rem;
}
.list-box .table td.end {
  width: 1%;
  padding-inline: 0 0.75rem;
}

/* A narrow page turns table rows into lines (style.css); the remove button stays on the item's line. */
.list-box .table tbody tr {
  flex-wrap: nowrap;
}

.list-box .table tbody tr > td.item {
  flex: 1 1 0;
}

@container view (max-width: 45rem) {
  .list-box .table td.end,
  .list-box .table td.tick {
    flex: none;
    width: auto;
  }
}

.list-box .table tr:last-child td {
  border-bottom: 0;
}

.cf-add {
  display: flex;
  flex-direction: row;
  gap: 0.5rem;
  padding: 0.75rem 1.25rem 0;
}

.cf-add .p-inputtext {
  flex: 1;
  min-width: 0;
}

.note.below {
  margin: 0;
  padding: 0 1.25rem 1rem;
}

.end {
  text-align: end;
}

.fixed-cols thead th.w-remove {
  width: 3.5rem;
}

.act-beside thead th:nth-child(1) {
  width: 6.5rem;
}

.act-beside thead th:nth-child(2) {
  width: 10rem;
}

.act-beside thead th:nth-child(4) {
  width: 10.5rem;
}

.act-beside thead th:nth-child(5) {
  width: 9rem;
}

/* Why a row cannot be undone, on two lines. */
.act-beside .end .muted {
  display: inline-block;
  min-width: 7rem;
  white-space: normal;
}

.act-beside thead th:nth-child(6) {
  width: 8rem;
}
</style>
