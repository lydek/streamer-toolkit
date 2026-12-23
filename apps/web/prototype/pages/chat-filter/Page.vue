<template>
  <!-- 聊天過濾: rules that delete, time out or ban, and what they caught. Drawn ahead of its backend, so everything
       here is memory only. -->
  <FullPage>
    <template #under-title>
      <RouterLink v-if="part === 'rules'" class="title-link" to="/chat-filter-log">{{ t('chatFilter.handledToday', { n: 7 }) }} <i class="pi pi-arrow-right" aria-hidden="true"></i></RouterLink>
      <span v-else class="title-note">{{ t('chatFilter.handledToday', { n: 7 }) }}</span>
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
                    :key="keys[`cf-${r}-${String(k)}`] ?? 0"
                    v-model="rules[r].limits[k]"
                    :input-id="`cf-${r}-${String(k)}`"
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
                  :key="keys[`cf-${r}-length`] ?? 0"
                  v-model="rules[r].duration"
                  :input-id="`cf-${r}-length`"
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

        <!-- One card, a tab per list; beside the rules it is as tall as they are and its rows scroll inside. -->
        <div class="side">
          <Tabs v-model:value="listTab" class="tbl-wrap lists">
            <TabList>
              <Tab v-for="list in lists" :key="list.id" :value="list.id">{{ t(`chatFilter.${list.id}`) }}</Tab>
            </TabList>
            <TabPanels>
            <TabPanel v-for="list in lists" :key="list.id" :value="list.id">
            <ShownList :ref="(c) => (shownLists[list.id] = c as Revealer)" whole unpin :items="sorted(list)" head-class="tbl-top" :label="t(`chatFilter.search.${list.id}`)" :text="(item) => item">
              <template #default="{ items: rows }">
                <!-- Above the rows: adding does not mean going past them first. -->
                <form class="cf-add" @submit.prevent="add(list)">
                  <InputText v-model="list.typed" :placeholder="t(list.hint)" :aria-label="t(list.label)" autocomplete="off" />
                  <Button type="submit" :label="t('chatFilter.addUrlButton')" icon="pi pi-plus" severity="secondary" />
                </form>
                <!-- A narrow list has no column heading to sort by. -->
                <TablePager compact class="list-sort" :page="0" :size="rows.length" :total="rows.length" :sizes="[rows.length]" :sort="sortOf(list)" :columns="sortColumns(list)" @sort="(s) => (sorts[list.id] = s)" />
                <!-- One row each, the remove button always at the row's end; every row, in a box of its own height that scrolls. -->
                <div v-if="list.items.length" class="list-box" :data-list="list.id">
                  <table class="fixed-cols table">
                    <thead>
                      <tr>
                        <SortTh column="item" :sort="sortOf(list)" @sort="(s) => pressed(list, s)">{{ t(`chatFilter.column.${list.id}`) }}</SortTh>
                        <th scope="col" class="w-remove"><span class="sr-only">{{ t('chatFilter.remove') }}</span></th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr v-for="item in rows" :key="item" :data-item="item" tabindex="-1">
                        <td>{{ item }}</td>
                        <td class="end">
                          <Button icon="pi pi-times" text rounded size="small" :aria-label="t('chatFilter.removeItem', { item })" @click="secondPress($event) || remove(list, item, $event)" />
                        </td>
                      </tr>
                    </tbody>
                  </table>
                </div>
                <p v-else class="empty-cell">{{ t(list.empty) }}</p>
            <p v-if="list.note" class="note below">{{ t(list.note) }}</p>
            </template>
            </ShownList>
            </TabPanel>
            </TabPanels>
          </Tabs>
        </div>
      </div>
      <!-- What was handled is its own page: the rules are set once, the log is read, and undone, while live. -->
      <div v-else class="log">
      <h2 id="cf-recent" class="sr-only" tabindex="-1">{{ t('chatFilter.recent') }}</h2>
      <p v-if="failedWrites" role="alert" class="banner error page">
        <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
        <span>{{ t('chatFilter.writeFailed', { n: failedWrites }) }}</span>
      </p>
      <section class="tbl-wrap" aria-labelledby="cf-recent">
        <ShownList v-slot="{ items: rows }" :items="recent" head-class="tbl-top" :label="t('chatFilter.search.recent')" :text="(r) => `${r.viewer} ${r.message}`">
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
            <tr v-for="r in rows" :key="r.at + r.viewer">
              <td :data-label="t('chatFilter.time')" class="muted">{{ r.at }}</td>
              <td :data-label="t('chatFilter.viewer')" class="to-end" :title="r.viewer">{{ r.viewer }}</td>
              <td class="msg" :data-label="t('chatFilter.message')" :title="r.message"><span v-focus-if-clipped class="clamp">{{ r.message }}</span></td>
              <td :data-label="t('chatFilter.ruleColumn')">{{ t(`chatFilter.rule.${r.rule}.name`) }}</td>
              <td :data-label="t('chatFilter.actionColumn')">
                {{ actionText(r) }} <span v-if="r.failed" class="failed">{{ t('chatFilter.failed') }}</span>
              </td>
              <td class="end" tabindex="-1">
                <span v-if="r.undone" class="muted">{{ t(r.undone === 'newer' ? 'chatFilter.newer' : 'chatFilter.undone') }}</span>
                <Button
                  v-else-if="r.action !== 'delete' && !r.failed"
                  :label="t('chatFilter.revoke')"
                  :aria-label="t('chatFilter.revokeLabel', { name: r.viewer, action: t(`chatFilter.short.${r.action}`) })"
                  text
                  size="small"
                  @click="undo(r, $event)"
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
import Tab from 'openvue/tab'
import TabList from 'openvue/tablist'
import TabPanel from 'openvue/tabpanel'
import TabPanels from 'openvue/tabpanels'
import Tabs from 'openvue/tabs'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, reactive, ref, nextTick } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from '../shell/ShownList.vue'
import TablePager from '../shell/TablePager.vue'
import { useRedraw } from '../shell/redraw'
import AppDialog from '../../../src/admin/AppDialog.vue'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import SortTh from '../../../src/admin/SortTh.vue'
import type { SortColumn, TableSort } from '../../../src/admin/tableSort'
import { errorToast, successToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'
import { formatList } from '../../../src/format'
import { groups } from '../viewers/store'
import { type Handled, type Rule, RULES, exempt, failedWrites, lists, recent, rules } from './store'
import { keepFocus, nextRow, secondPress } from '../../../src/admin/page'

const ACTIONS = ['delete', 'timeout', 'ban']
const UNITS = ['s', 'm', 'h', 'd']
const SECONDS: Record<string, number> = { s: 1, m: 60, h: 3600, d: 86400 }
const MAX_TIMEOUT_DAYS = limits.chatFilter.timeoutMaxSeconds / SECONDS.d!

// The rules, or what was handled: two pages of the 聊天 group (/chat-filter, /chat-filter-log).
withDefaults(defineProps<{ part?: 'rules' | 'log' }>(), { part: 'rules' })
const { t } = useI18n()
const toast = useToast()
const info = (summary: string) => toast.add({ severity: 'info', summary, life: 3000 })
const { keys, redraw } = useRedraw()

function atLeast(r: Rule, limit: string) {
  const { limits, least } = rules[r]
  if (limits[limit]! >= least[limit]!) return
  limits[limit] = least[limit]!
  void redraw(`cf-${r}-${limit}`)
  info(t('chatFilter.least', { n: least[limit] }))
}
function cap(r: Rule) {
  const max = (MAX_TIMEOUT_DAYS * SECONDS.d!) / SECONDS[rules[r].unit]!
  if (rules[r].duration <= max) return
  rules[r].duration = max
  void redraw(`cf-${r}-length`)
  info(t('chatFilter.longest', { n: MAX_TIMEOUT_DAYS }))
}

type List = (typeof lists)[number]
type Revealer = { reveal: (match: (item: string) => boolean) => void } | null
const shownLists: Record<string, Revealer> = {}
const terms = computed(() => lists[0]!.items)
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
const byText = new Intl.Collator('zh-TW', { numeric: true }).compare
function sorted(list: List) {
  const sort = sortOf(list)
  const rows = sort.by === 'added' ? [...list.items] : [...list.items].sort(byText)
  return sort.order === 'asc' ? rows : rows.reverse()
}
async function add(to: List) {
  const item = to.clean(to.typed)
  if (!to.valid(item)) return toast.add(errorToast(t(to.bad)))
  if (to.items.some((x) => x.toLowerCase() === item.toLowerCase())) return info(t('chatFilter.listed', { item }))
  to.items.push(item)
  to.typed = ''
  shownLists[to.id]?.reveal((x) => x === item)
  toast.add(successToast(t(to.added, { item })))
  // Added last, at the foot of the box: scrolled into sight.
  await nextTick()
  document.querySelector(`.list-box[data-list="${to.id}"]`)?.querySelector<HTMLElement>(`tr[data-item="${CSS.escape(item)}"]`)?.scrollIntoView({ block: 'nearest' })
}
// Focus goes to the row that took its place, not to its button (the same key would remove it too), else to the card's input.
function remove(from: List, item: string, event: Event) {
  const button = event.currentTarget as HTMLElement
  const card = button.closest('[role="tabpanel"]')!
  const next = nextRow('[data-item]', button.closest('tr'), card)
  from.items.splice(from.items.indexOf(item), 1)
  info(t(from.removed, { item }))
  void keepFocus(() => next() ?? card.querySelector<HTMLElement>('.cf-add input'))
}

// 不受影響的人: the broadcaster and mods always; the others (exempt) as ticked.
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
    ...['VIP', t('chatFilter.subscriber'), ...groups.map((g) => g.name)].map((name) => ({ name, on: !!exempt[name] })),
  ]
  exemptDialog.value!.open()
}
function saveExempt() {
  for (const key of Object.keys(exempt)) delete exempt[key]
  for (const p of draft.value) if (!p.fixed) exempt[p.name] = p.on
  exemptDialog.value?.close()
  toast.add(successToast(t('chatFilter.exemptSaved')))
}

const actionText = (r: Handled) =>
  r.action === 'timeout'
    ? t('chatFilter.timeoutFor', { action: t('chatFilter.actions.timeout'), n: r.duration, unit: t(`chatFilter.units.${r.unit}`) })
    : t(`chatFilter.short.${r.action}`)
// The pressed button becomes words: the focus goes to them, never to the next viewer's button.
function undo(r: Handled, event: Event) {
  const cell = (event.currentTarget as HTMLElement).closest('td')
  r.undone = r.undo ?? 'done'
  if (r.undone === 'done') toast.add(successToast(t('chatFilter.unblocked', { name: r.viewer, action: t(`chatFilter.short.${r.action}`) })))
  void keepFocus(() => cell)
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
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  min-width: 0;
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

/* Its table never scrolls sideways (it scrolls down, in .list-box), so the card is no scroll box: a pinned heading would bind
   to the card and sit pushed down over the add form (ShownList's rule for cards without a table). */
.side .tbl-wrap {
  overflow-x: clip;
}

/* In line with the box to add from, above it. */
.lists .list-sort.pager.compact {
  width: auto;
  margin: 0.75rem 1.25rem 0;
}

/* Every row, in a box of its own height: a long list scrolls instead of running down the page. */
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

.list-box .table td.end {
  width: 1%;
  padding-inline: 0 0.75rem;
}

/* A narrow page turns table rows into lines (style.css); the remove button stays on the item's line. */
.list-box .table tbody tr {
  flex-wrap: nowrap;
}

.list-box .table tbody tr > td:first-child {
  flex: 1 1 0;
}

@container view (max-width: 45rem) {
  .list-box .table td.end {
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
  width: 8rem;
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
