<template>
  <!-- 聊天過濾: rules that delete, time out or ban, and the record of what was done (docs/modules/chat-filter.md).
       who is exempt, and a link to Twitch AutoMod. -->
  <FullPage>
    <template #under-title>
      <button v-if="record" type="button" class="title-link" @click="jump">{{ t('chatFilter.handledToday', { n: record.today }) }} <i class="pi pi-arrow-down" aria-hidden="true"></i></button>
    </template>
    <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="retry" />
    <div v-else-if="s" class="chat-filter">
      <div class="split">
        <FormPanel :heading="t('chatFilter.rules')">
          <div v-for="r in RULES" :key="r" class="cf-row" :data-rule="r">
            <div class="cf-name">
              <label :for="`cf-${r}`">{{ t(`chatFilter.rule.${r}.name`) }}</label>
              <i18n-t :keypath="r === 'terms' ? 'chatFilter.termsCount' : `chatFilter.rule.${r}.hint`" tag="small" scope="global" class="limits">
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
                <InputNumber
                  :key="redrawn[r] ?? 0"
                  :model-value="durationOf(r)"
                  :input-id="`cf-length-${r}`"
                  :min="1"
                  :max-fraction-digits="0"
                  :use-grouping="false"
                  :allow-empty="false"
                  input-class="num-input"
                  :aria-label="t('chatFilter.duration', { name: t(`chatFilter.rule.${r}.name`) })"
                  @update:model-value="setDuration(r, $event)"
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

        <div class="side">
          <section v-for="list in lists" :key="list.id" class="tbl-wrap" :aria-labelledby="`cf-${list.id}`">
            <ShownList :ref="(c) => (shownLists[list.id] = c as Revealer)" :items="s[list.field]" head-class="tbl-top" :label="t(`chatFilter.search.${list.id}`)" :text="(item) => item">
              <template #head>
                <h3 :id="`cf-${list.id}`" class="tbl-head">{{ t(`chatFilter.${list.id}`) }}</h3>
              </template>
              <template #default="{ items: rows }">
                <p v-if="s[list.field].length" class="chips">
                  <span v-for="item in rows" :key="item" class="chip">
                    {{ item }}
                    <button type="button" :aria-label="t('chatFilter.removeItem', { item })" @click="remove(list, item, $event)">×</button>
                  </span>
                </p>
                <p v-else class="empty-cell">{{ t(list.empty) }}</p>
              </template>
            </ShownList>
            <form class="cf-add" @submit.prevent="add(list)">
              <InputText v-model="list.typed" :placeholder="t(list.hint)" :aria-label="t(list.label)" autocomplete="off" />
              <Button type="submit" :label="t('chatFilter.addUrlButton')" icon="pi pi-plus" severity="secondary" />
            </form>
            <p v-if="list.note" class="note below">{{ t(list.note) }}</p>
          </section>
        </div>
      </div>

      <h2 id="cf-recent" ref="logHead" tabindex="-1">{{ t('chatFilter.recent') }}</h2>
      <p v-if="record?.failed_writes" role="alert" class="banner error page">
        <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
        <span>{{ t('chatFilter.writeFailed', { n: record.failed_writes }) }}</span>
      </p>
      <section class="tbl-wrap" aria-labelledby="cf-recent">
        <p v-if="recordFailed" role="alert" class="empty-cell">{{ recordFailed }}</p>
        <ShownList v-else-if="record?.items.length" v-slot="{ items: rows }" :items="record.items" head-class="tbl-top" :label="t('chatFilter.search.recent')" :text="(row) => `${row.user_name} ${row.message}`">
        <table class="table">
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
              <td :data-label="t('chatFilter.viewer')">{{ row.user_name }}</td>
              <td class="msg" :data-label="t('chatFilter.message')">{{ row.message }}</td>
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
        <Button :label="t('chatFilter.save')" @click="saveExempt" />
        <Button :label="t('features.cancel')" text @click="exemptDialog?.close()" />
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
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, reactive, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import LoadFailed from './LoadFailed.vue'
import ShownList from './ShownList.vue'
import { api, ApiError, client, type Schemas } from './api'
import limits from '../api/limits.json'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import FormPanel from './FormPanel.vue'
import FullPage from './FullPage.vue'
import { useLiveEvents } from './liveState'
import { twitchOverview } from './status'
import { errorToast, infoToast, successToast } from './toasts'
import { formatDayClock, formatList } from '../format'
import { WS_RETRY_MS } from '../overlay/socket'
import { latestOnly } from './latest'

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

/** The fields of `now` that are no longer as they were in `sent`. */
const changedSince = (sent: Settings, now: Settings): Partial<Settings> =>
  Object.fromEntries((Object.keys(now) as (keyof Settings)[]).filter((k) => JSON.stringify(now[k]) !== JSON.stringify(sent[k])).map((k) => [k, now[k]]))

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
// A new key draws the number field afresh: at the limit already, its value would not change and it would go on showing
// what was typed.
const redrawn = reactive({} as Partial<Record<Rule, number>>)
async function setTimeoutSeconds(r: Rule, seconds: number) {
  s.value![r].timeout_seconds = Math.min(seconds, MAX_TIMEOUT)
  if (seconds <= MAX_TIMEOUT) return
  toast.add(infoToast(t('chatFilter.longest', { n: MAX_TIMEOUT_DAYS })))
  const id = `cf-length-${r}`
  const typing = document.activeElement?.id === id
  redrawn[r] = (redrawn[r] ?? 0) + 1
  await nextTick()
  if (typing) document.getElementById(id)?.focus()
}
function setDuration(r: Rule, n: number | null) {
  if (n !== null) void setTimeoutSeconds(r, n * SECONDS[units[r]])
}
// The number stays and the unit changes what it means.
function setUnit(r: Rule, unit: Unit) {
  const n = durationOf(r)
  units[r] = unit
  void setTimeoutSeconds(r, n * SECONDS[unit])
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

const logHead = ref<HTMLElement>()
function jump() {
  logHead.value?.scrollIntoView({ block: 'start' })
  logHead.value?.focus({ preventScroll: true })
}

// The snapshot covers what changed while the socket was down.
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (msg.type === 'chat_filter.changed' || msg.type === 'snapshot') void loadRecord()
})
void loadRecord()

// 封鎖字詞 and 允許的網址: removable tags with a box under them.
const lists = reactive([
  { id: 'terms', field: 'blocked_terms' as const, typed: '', empty: 'chatFilter.noTerms', hint: 'chatFilter.termHint', label: 'chatFilter.addTerm', note: '', added: 'chatFilter.termAdded', removed: 'chatFilter.termRemoved' },
  { id: 'urls', field: 'allowed_urls' as const, typed: '', empty: 'chatFilter.noUrls', hint: 'chatFilter.urlHint', label: 'chatFilter.addUrl', note: 'chatFilter.urlNote', added: 'chatFilter.urlAdded', removed: 'chatFilter.urlRemoved' },
])
type List = (typeof lists)[number]
type Revealer = { reveal: (match: (item: string) => boolean) => void } | null
const shownLists: Record<string, Revealer> = {}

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
  if (added) shownLists[to.id]?.reveal((x) => x === s.value![to.field].at(-1))
}

// Focus goes to the tag that took its place, else to the card's input.
async function remove(from: List, item: string, event: Event) {
  const button = event.currentTarget as HTMLElement
  const card = button.closest('section')!
  const at = [...card.querySelectorAll('.chip button')].indexOf(button)
  if (!(await put((now) => ({ [from.field]: now[from.field].filter((x) => x !== item) })))) return
  toast.add(infoToast(t(from.removed, { item })))
  await nextTick()
  const left = card.querySelectorAll<HTMLElement>('.chip button')
  ;(left[Math.min(at, left.length - 1)] ?? card.querySelector('.cf-add input'))?.focus()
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

.chat-filter {
  display: grid;
  gap: 1rem;
  max-width: 90rem;
}

.chat-filter small,
.note {
  color: var(--p-text-muted-color);
}

.chat-filter .tbl-wrap {
  margin-top: 0;
}

h2#cf-recent {
  margin: 0;
  font-size: 1.125rem;
  scroll-margin-top: 10rem;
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
  cursor: pointer;
}

.muted {
  color: var(--p-text-muted-color);
}

.failed {
  color: var(--p-red-400);
}

td.msg {
  overflow-wrap: anywhere;
}

td.end {
  text-align: end;
}

@container view (max-width: 45rem) {
  td.msg {
    grid-column: 1 / -1;
  }
}

.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(18rem, 24rem);
  gap: 1rem;
  align-items: start;
}

@container view (max-width: 64rem) {
  .split {
    grid-template-columns: minmax(0, 1fr);
  }
}

.side {
  display: grid;
  gap: 1rem;
  min-width: 0;
}

/* Name over its explanation on the left, the action and switch on the right. */
.cf-row {
  display: grid;
  grid-template-columns: minmax(12rem, 1fr) auto auto;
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

/* Narrow: the switch stays beside the name, the action goes under both. */
@container view (max-width: 45rem) {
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

.chat-filter :deep(.num-input) {
  width: 4rem;
}

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  max-width: none;
  margin: 0;
  padding: 0.75rem 1.25rem 0;
}

.picks {
  display: grid;
  gap: 0.5rem;
  margin: 0.75rem 0;
}

.pick {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.cf-add {
  display: flex;
  flex-direction: row;
  gap: 0.5rem;
  padding: 0.75rem 1.25rem 1rem;
}

.cf-add .p-inputtext {
  flex: 1;
  min-width: 0;
}

.note {
  margin: 0;
  font-size: 0.875rem;
}

.note.below {
  padding: 0 1.25rem 1rem;
}

.chip {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0.125rem 0.375rem 0.125rem 0.625rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.875rem;
  overflow-wrap: anywhere;
}

.chip button {
  min-width: 1.5rem;
  min-height: 1.5rem;
  margin: -0.125rem -0.25rem -0.125rem 0;
  padding: 0;
  border: 0;
  background: none;
  color: var(--p-surface-400);
  font: inherit;
  cursor: pointer;
}
</style>
