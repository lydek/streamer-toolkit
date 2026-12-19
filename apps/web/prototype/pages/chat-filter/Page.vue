<template>
  <!-- 聊天過濾: rules that delete, time out or ban, and what they caught. Drawn ahead of its backend, so everything
       here is memory only. -->
  <FullPage>
    <template #under-title>
      <RouterLink v-if="part === 'rules'" class="title-link" to="/chat-filter-log">{{ t('chatFilter.handledToday', { n: 7 }) }} <i class="pi pi-arrow-right" aria-hidden="true"></i></RouterLink>
      <span v-else class="muted">{{ t('chatFilter.handledToday', { n: 7 }) }}</span>
    </template>
    <div class="chat-filter">
      <div v-if="part === 'rules'" class="split">
        <FormPanel :heading="t('chatFilter.rules')">
          <div v-for="r in RULES" :key="r" class="cf-row">
            <div class="cf-name">
              <label :for="`cf-${r}`">{{ t(`chatFilter.rule.${r}.name`) }}</label>
              <i18n-t :keypath="r === 'terms' ? 'chatFilter.termsCount' : `chatFilter.rule.${r}.hint`" tag="small" scope="global" class="limits">
                <template #n>{{ terms.length }}</template>
                <template v-for="(_, k) in rules[r].limits" :key="k" #[k]>
                  <InputNumber
                    v-model="rules[r].limits[k]"
                    :max-fraction-digits="0"
                    :use-grouping="false"
                    :allow-empty="false"
                    input-class="num-input"
                    :aria-label="t(`chatFilter.limits.${r}.${k}`)"
                    @update:model-value="atLeast(r, String(k))"
                  />
                </template>
              </i18n-t>
            </div>
            <span class="action">
              <Select v-model="rules[r].action" :input-id="`cf-${r}`" :aria-label="t('chatFilter.actionFor', { name: t(`chatFilter.rule.${r}.name`) })" :options="ACTIONS" :option-label="(a: string) => t(`chatFilter.actions.${a}`)" />
              <span v-if="rules[r].action === 'timeout'" class="dur">
                <InputNumber
                  v-model="rules[r].duration"
                  :min="1"
                  :max-fraction-digits="0"
                  :use-grouping="false"
                  :allow-empty="false"
                  input-class="num-input"
                  :aria-label="t('chatFilter.duration', { name: t(`chatFilter.rule.${r}.name`) })"
                  @update:model-value="cap(r)"
                />
                <Select
                  v-model="rules[r].unit"
                  :options="UNITS"
                  :option-label="(u: string) => t(`chatFilter.units.${u}`)"
                  :aria-label="t('chatFilter.unit', { name: t(`chatFilter.rule.${r}.name`) })"
                  @update:model-value="cap(r)"
                />
              </span>
            </span>
            <ToggleSwitch v-model="rules[r].on" :aria-label="t('chatFilter.enabled', { name: t(`chatFilter.rule.${r}.name`) })" />
          </div>
          <div class="cf-row">
            <div class="cf-name">
              <span>{{ t('chatFilter.exempt') }}</span>
              <small>{{ exemptSummary }}</small>
            </div>
            <Button class="end" :label="t('chatFilter.change')" text size="small" @click="editExempt" />
          </div>
          <div class="cf-row">
            <div class="cf-name">
              <span>{{ t('chatFilter.automod') }}</span>
              <small>{{ t('chatFilter.automodWhere') }}</small>
            </div>
            <Button class="end" :label="t('chatFilter.open')" icon="pi pi-external-link" text size="small" @click="info(t('chatFilter.automodOpened'))" />
          </div>
        </FormPanel>

        <div class="side">
          <section v-for="list in lists" :key="list.id" class="tbl-wrap" :aria-labelledby="`cf-${list.id}`">
            <ShownList :ref="(c) => (shownLists[list.id] = c as Revealer)" :sizes="[10, 20, 40]" :items="list.items" head-class="tbl-top" :label="t(`chatFilter.search.${list.id}`)" :text="(item) => item">
              <template #head>
                <h3 :id="`cf-${list.id}`" class="tbl-head">{{ t(`chatFilter.${list.id}`) }}</h3>
              </template>
              <template #default="{ items: rows }">
                <!-- Above the chips: adding does not mean going past them first. -->
                <form class="cf-add" @submit.prevent="add(list)">
                  <InputText v-model="list.typed" :placeholder="t(list.hint)" :aria-label="t(list.label)" autocomplete="off" />
                  <Button type="submit" :label="t('chatFilter.addUrlButton')" icon="pi pi-plus" severity="secondary" />
                </form>
                <p v-if="list.items.length" class="chips">
                  <span v-for="item in rows" :key="item" class="chip">
                    {{ item }}
                    <button type="button" :aria-label="t('chatFilter.removeItem', { item })" @click="remove(list, item, $event)">×</button>
                  </span>
                </p>
                <p v-else class="empty-cell">{{ t(list.empty) }}</p>
            <p v-if="list.note" class="note below">{{ t(list.note) }}</p>
            </template>
            </ShownList>
          </section>
        </div>
      </div>
      <!-- What was handled is its own page: the rules are set once, the log is read, and undone, while live. -->
      <div v-else class="log">
      <h2 id="cf-recent" class="sr-only">{{ t('chatFilter.recent') }}</h2>
      <section class="tbl-wrap" aria-labelledby="cf-recent">
        <ShownList v-slot="{ items: rows }" :items="recent" head-class="tbl-top" :label="t('chatFilter.search.recent')" :text="(r) => `${r.viewer} ${r.message}`">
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
            <tr v-for="r in rows" :key="r.at + r.viewer">
              <td :data-label="t('chatFilter.time')" class="muted">{{ r.at }}</td>
              <td :data-label="t('chatFilter.viewer')" :title="r.viewer">{{ r.viewer }}</td>
              <td class="msg" :data-label="t('chatFilter.message')" :title="r.message"><span class="clamp" tabindex="0">{{ r.message }}</span></td>
              <td :data-label="t('chatFilter.ruleColumn')">{{ t(`chatFilter.rule.${r.rule}.name`) }}</td>
              <td :data-label="t('chatFilter.actionColumn')">
                {{ actionText(r) }} <span v-if="r.failed" class="failed">{{ t('chatFilter.failed') }}</span>
              </td>
              <td class="end">
                <span v-if="r.undone" class="muted">{{ t(r.undone === 'newer' ? 'chatFilter.newer' : 'chatFilter.undone') }}</span>
                <Button
                  v-else-if="r.action !== 'delete' && !r.failed"
                  :label="t('chatFilter.revoke')"
                  :aria-label="t('chatFilter.revokeLabel', { name: r.viewer, action: t(`chatFilter.short.${r.action}`) })"
                  text
                  size="small"
                  @click="undo(r)"
                />
              </td>
            </tr>
          </tbody>
        </table>
        </ShownList>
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
        <span v-for="(p, i) in draft" v-show="matches(p.name)" :key="p.name" class="pick">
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
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, reactive, ref, nextTick } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from '../shell/ShownList.vue'
import AppDialog from '../../../src/admin/AppDialog.vue'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { errorToast, successToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'
import { formatList } from '../../../src/format'
import { groups } from '../viewers/store'
import { grow, line, login, person, word } from '../../many'

const RULES = ['terms', 'links', 'repeats', 'emotes', 'caps', 'chars'] as const
type Rule = (typeof RULES)[number]
const ACTIONS = ['delete', 'timeout', 'ban']
const UNITS = ['s', 'm', 'h', 'd']
const SECONDS: Record<string, number> = { s: 1, m: 60, h: 3600, d: 86400 }
const MAX_TIMEOUT_DAYS = limits.chatFilter.timeoutMaxSeconds / SECONDS.d!

// The rules, or what was handled: two pages of the 聊天 group (/chat-filter, /chat-filter-log).
withDefaults(defineProps<{ part?: 'rules' | 'log' }>(), { part: 'rules' })
const { t } = useI18n()
const toast = useToast()
const info = (summary: string) => toast.add({ severity: 'info', summary, life: 3000 })

// The old prototype's defaults: repeats and repeated characters are timed out, the rest deleted.
const rule = (action: string, duration: number, unit: string, on: boolean, limits: Record<string, number> = {}, least: Record<string, number> = {}) => ({
  action,
  duration,
  unit,
  on,
  limits,
  least,
})
const rules = reactive({
  terms: rule('delete', 10, 'm', true),
  links: rule('delete', 10, 'm', true),
  repeats: rule('timeout', 1, 'm', true, { seconds: 30, times: 3 }, { seconds: 1, times: 2 }),
  emotes: rule('delete', 10, 'm', true, { count: 15 }, { count: 1 }),
  caps: rule('delete', 10, 'm', false, { count: 10 }, { count: 5 }),
  chars: rule('timeout', 30, 's', true, { count: 12 }, { count: 3 }),
})
function atLeast(r: Rule, limit: string) {
  const { limits, least } = rules[r]
  if (limits[limit]! >= least[limit]!) return
  limits[limit] = least[limit]!
  info(t('chatFilter.least', { n: least[limit] }))
}
function cap(r: Rule) {
  const max = (MAX_TIMEOUT_DAYS * SECONDS.d!) / SECONDS[rules[r].unit]!
  if (rules[r].duration <= max) return
  rules[r].duration = max
  info(t('chatFilter.longest', { n: MAX_TIMEOUT_DAYS }))
}

// 封鎖字詞 and 允許的網址: removable tags with a box under them.
const list = (id: 'terms' | 'urls', items: string[], clean: (v: string) => string, valid: (v: string) => boolean) => ({
  id,
  items,
  typed: '',
  clean,
  valid,
  ...(id === 'terms'
    ? { empty: 'chatFilter.noTerms', hint: 'chatFilter.termHint', label: 'chatFilter.addTerm', note: '', bad: 'chatFilter.badTerm', added: 'chatFilter.termAdded', removed: 'chatFilter.termRemoved' }
    : { empty: 'chatFilter.noUrls', hint: 'chatFilter.urlHint', label: 'chatFilter.addUrl', note: 'chatFilter.urlNote', bad: 'chatFilter.badUrl', added: 'chatFilter.urlAdded', removed: 'chatFilter.urlRemoved' }),
})
const lists = reactive([
  list(
    'terms',
    grow(['廣告字詞', '買粉', '*爆雷*', '代刷', '加我好友', '點我領取', '免費小奇點', '刷觀看', 'follow4follow', '出售帳號', '私訊價格', '代練'], Infinity, word),
    (v) => v.trim(),
    (v) => v.replaceAll('*', '').trim() !== '',
  ),
  list(
    'urls',
    grow(['twitch.tv', 'clips.twitch.tv', 'youtube.com', 'youtu.be'], Infinity, (i) => `${login(i).replaceAll('_', '-')}.example.com`),
    // Down to the domain.
    (v) => v.trim().toLowerCase().replace(/^https?:\/\//, '').replace(/^www\./, '').split(/[/?#]/)[0]!,
    (v) => /^[a-z0-9-]+(\.[a-z0-9-]+)+$/.test(v),
  ),
])
type List = (typeof lists)[number]
type Revealer = { reveal: (match: (item: string) => boolean) => void } | null
const shownLists: Record<string, Revealer> = {}
const terms = computed(() => lists[0]!.items)
function add(to: List) {
  const item = to.clean(to.typed)
  if (!to.valid(item)) return toast.add(errorToast(t(to.bad)))
  if (to.items.some((x) => x.toLowerCase() === item.toLowerCase())) return info(t('chatFilter.listed', { item }))
  to.items.push(item)
  to.typed = ''
  shownLists[to.id]?.reveal((x) => x === item)
  toast.add(successToast(t(to.added, { item })))
}
// Focus goes to the chip that took its place, else to the card's input.
async function remove(from: List, item: string, event: Event) {
  const button = event.currentTarget as HTMLElement
  const card = button.closest('section')!
  const at = [...card.querySelectorAll('.chip button')].indexOf(button)
  from.items.splice(from.items.indexOf(item), 1)
  info(t(from.removed, { item }))
  await nextTick()
  const left = card.querySelectorAll<HTMLElement>('.chip button')
  ;(left[Math.min(at, left.length - 1)] ?? card.querySelector('.cf-add input'))?.focus()
}

// 不受影響的人: the broadcaster and mods always; the others, custom roles included, as ticked.
const exempt = reactive<Record<string, boolean>>({ VIP: true, 訂閱者: true })
const fixedWho = computed(() => [t('chatFilter.broadcaster'), t('chatFilter.mods')])
const exemptSummary = computed(() => formatList([...fixedWho.value, ...Object.keys(exempt).filter((k) => exempt[k])]))
const exemptDialog = ref<InstanceType<typeof AppDialog>>()
// Hidden, not left out: the ticks and their ids stay with their rows.
const pickFilter = ref('')
const matches = (name: string) => name.toLowerCase().includes(pickFilter.value.trim().toLowerCase())
const draft = ref<{ name: string; on: boolean; fixed?: boolean }[]>([])
function editExempt() {
  pickFilter.value = ''
  draft.value = [
    { name: formatList(fixedWho.value), on: true, fixed: true },
    ...['VIP', '訂閱者', ...groups.map((g) => g.name)].map((name) => ({ name, on: !!exempt[name] })),
  ]
  exemptDialog.value!.open()
}
function saveExempt() {
  for (const key of Object.keys(exempt)) delete exempt[key]
  for (const p of draft.value) if (!p.fixed) exempt[p.name] = p.on
  exemptDialog.value?.close()
  toast.add(successToast(t('chatFilter.exemptSaved')))
}

interface Handled {
  at: string
  viewer: string
  message: string
  rule: Rule
  action: 'ban' | 'timeout' | 'delete'
  duration?: number
  unit?: string
  failed?: boolean
  /** What 解除 answers: done, or acted on again since. */
  undo?: 'newer'
  undone?: 'done' | 'newer'
}
const recent = reactive<Handled[]>(grow<Handled>([
  { at: '11/18 21:35', viewer: 'spam_bot_9', message: '便宜買粉 加我…', rule: 'terms', action: 'ban' },
  { at: '11/18 21:12', viewer: '小雨', message: '哈哈哈哈哈哈哈哈哈哈哈哈', rule: 'chars', action: 'timeout', duration: 30, unit: 's' },
  { at: '11/18 20:58', viewer: '路人甲', message: '看這裡 abc-shop.com', rule: 'links', action: 'delete' },
  { at: '11/18 20:41', viewer: '橘子', message: '晚安晚安', rule: 'repeats', action: 'timeout', duration: 1, unit: 'm', undo: 'newer' },
  { at: '11/17 22:03', viewer: 'spam_bot_3', message: '代刷找我', rule: 'terms', action: 'ban', failed: true },
], Infinity, (i) => ({ at: '11/16 21:00', viewer: person(i), message: line(i), rule: 'links', action: 'delete' })))
const actionText = (r: Handled) =>
  r.action === 'timeout'
    ? t('chatFilter.timeoutFor', { action: t('chatFilter.actions.timeout'), n: r.duration, unit: t(`chatFilter.units.${r.unit}`) })
    : t(`chatFilter.short.${r.action}`)
function undo(r: Handled) {
  r.undone = r.undo ?? 'done'
  if (r.undone === 'done') toast.add(successToast(t('chatFilter.unblocked', { name: r.viewer, action: t(`chatFilter.short.${r.action}`) })))
}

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
}

.chat-filter .muted,
.chat-filter small,
.note {
  color: var(--p-text-muted-color);
}

.chat-filter .tbl-wrap {
  margin-top: 0;
}

.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(18rem, 24rem);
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

@media (max-width: 600px) {
  .cf-row > .end {
    grid-column: 1 / -1;
    justify-self: start;
  }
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

.chips {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  max-width: none;
  margin: 0;
  padding: 0.75rem 1.25rem 1rem;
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

.end {
  text-align: end;
}
</style>
