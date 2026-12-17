<template>
  <!-- 觀眾詳細 (prototype dlg-viewer). -->
  <AppDialog ref="dialog" class="sheet viewer-dialog" aria-labelledby="vd-title">
    <template v-if="viewer">
      <div class="head">
        <ViewerAvatar :name="viewer.name" :color="viewer.color" />
        <div>
          <h2 id="vd-title" ref="title" tabindex="-1">{{ viewer.name }}</h2>
          <span class="muted">{{ t('viewers.firstSeen', { login: viewer.login, date: viewer.firstSeen }) }}</span>
        </div>
      </div>
      <div class="roles" @keydown.esc="onEsc">
        <RoleChip v-if="viewer.twitch" :kind="viewer.twitch" :name="t(`viewers.roles.${viewer.twitch}`)" />
        <RoleChip v-for="g in allRoles ? viewer.groups : viewer.groups.slice(0, HELD_SHOWN)" :key="g.name" :name="g.name" :color="g.color">
          <button type="button" class="x" :aria-label="t('viewers.removeRole', { name: g.name })" @click="member(g, false)">×</button>
        </RoleChip>
        <Button v-if="viewer.groups.length > HELD_SHOWN" :label="allRoles ? t('shownList.less') : t('shownList.all', { n: viewer.groups.length })" text size="small" :aria-expanded="allRoles" @click="allRoles = !allRoles" />
        <RoleChip v-if="viewer.test" kind="test" :name="t('viewers.roles.test')" />
        <Button ref="add" :label="t('viewers.addRole')" :icon="picking ? 'pi pi-chevron-up' : 'pi pi-chevron-down'" icon-pos="right" text size="small" aria-controls="vd-pick" :aria-expanded="picking" @click="togglePick" />
      </div>
      <!-- Under the button, as tall as eight or so roles at most, then it scrolls; a long list gets a search. Esc closes it, not the dialog (`onEsc`, from the role row and from the list). -->
      <div v-show="picking" id="vd-pick" ref="pick" class="pick" @keydown.esc="onEsc">
        <InputText v-if="rest.length > SEARCH_FROM" v-model="pickFilter" class="pick-search" autocomplete="off" :placeholder="t('viewers.pickSearch')" :aria-label="t('viewers.pickSearch')" />
        <ul v-if="listed.length" class="options">
          <li v-for="g in listed" :key="g.name">
            <button type="button" class="option" :aria-label="t('viewers.addRoleLabel', { name: g.name })" @click="member(g, true)">
              <i class="pi pi-plus" aria-hidden="true"></i>
              <RoleChip :name="g.name" :color="g.color" />
            </button>
          </li>
        </ul>
        <span v-else class="muted">{{ t(pickFilter.trim() ? 'viewers.pickNone' : groups.length ? 'viewers.inAll' : 'viewers.noGroups') }}</span>
      </div>
      <dl class="stats">
        <div><dt>{{ t('viewers.total') }}</dt><dd>{{ viewer.checkins }}</dd></div>
        <div><dt>{{ t('viewers.stamps') }}</dt><dd>{{ viewer.stamps }}</dd></div>
        <div><dt>{{ t('viewers.card') }}</dt><dd>{{ viewer.card }}</dd></div>
        <div><dt>{{ t('viewers.guessedDeaths') }}</dt><dd>{{ viewer.guessed }}</dd></div>
      </dl>
      <!-- The total itself is never edited: only a past business day can be added, once per day. -->
      <form class="adjust" @submit.prevent="checkIn">
        <h3>{{ t('viewers.backfill') }}</h3>
        <div>
          <InputText v-model="date" type="date" :max="today()" required :aria-label="t('viewers.backfillDay')" />
          <Button type="submit" :label="dateLabel" />
        </div>
      </form>
      <form class="adjust" @submit.prevent="deduct">
        <h3>{{ t('viewers.deduct') }}</h3>
        <div>
          <InputText v-model="count" type="number" min="1" :max="viewer.stamps" required class="count" :aria-label="t('viewers.deductCount')" />
          <InputText v-model="reason" class="reason" :placeholder="t('viewers.reasonHint')" :aria-label="t('viewers.reason')" />
          <Button type="submit" :label="t('viewers.deductOk')" />
        </div>
      </form>
      <div>
        <h3>{{ t('viewers.history') }}</h3>
        <AuditList class="vd-history" :entries="audit.filter((a) => a.who === viewer!.name)" />
      </div>
      <p class="sr-only" role="status">{{ said }}</p>
      <div class="buttons sheet-actions">
        <label class="test"><Checkbox v-model="viewer.test" binary @change="markTest" />{{ t('viewers.roles.test') }}</label>
        <Button :label="t('viewers.delete')" severity="danger" text @click="askRemove" />
        <Button :label="t('viewers.close')" severity="secondary" @click="dialog?.close()" />
      </div>
      <!-- Inside the dialog, so it opens over it. -->
      <FeatureConfirm ref="confirm" />
    </template>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import FeatureConfirm from '../../../src/admin/FeatureConfirm.vue'
import { errorToast, successToast } from '../../../src/admin/toasts'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'
import AuditList from './AuditList.vue'
import RoleChip from './RoleChip.vue'
import { type Group, type Viewer, audit, groups, log, viewers } from './store'

const emit = defineEmits<{ removed: [] }>()
const { t } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const confirm = ref<InstanceType<typeof FeatureConfirm>>()
const title = ref<HTMLElement>()
const add = ref<{ $el: HTMLElement }>()
const viewer = ref<Viewer>()
const picking = ref(false)
const pick = ref<HTMLElement>()
const pickFilter = ref('')
/** The search box shows from this many roles left to pick. */
const SEARCH_FROM = 8
const date = ref('')
const count = ref('1')
const reason = ref('')
const said = ref('')
// The days added by hand in this session, per viewer (login).
const backfilled = reactive(new Map<string, Set<string>>())

const today = () => new Date().toLocaleDateString('sv')
const day = () => date.value.slice(5).replace('-', '/')
// About three lines of chips; the rest open from a button.
const HELD_SHOWN = 8
const allRoles = ref(false)
watch(() => viewer.value?.login, () => (allRoles.value = false))
const rest = computed(() => groups.filter((g) => !viewer.value?.groups.includes(g)))
const listed = computed(() => {
  const word = pickFilter.value.trim().toLowerCase()
  return word ? rest.value.filter((g) => g.name.toLowerCase().includes(word)) : rest.value
})
// The button names the day: a wrong check-in cannot be removed.
const dateLabel = computed(() => (date.value === today() ? t('viewers.addToday') : date.value ? t('viewers.addDay', { day: day() }) : t('viewers.add')))

async function open(who: Viewer) {
  viewer.value = who
  picking.value = false
  pickFilter.value = ''
  date.value = today()
  count.value = '1'
  reason.value = said.value = ''
  await nextTick()
  dialog.value?.open()
  title.value?.focus()
}
defineExpose({ open })

function record(text: string, note = '') {
  log(viewer.value!.name, text, note)
  said.value = text
}
async function togglePick() {
  picking.value = !picking.value
  if (!picking.value) return void (pickFilter.value = '')
  await nextTick()
  pick.value?.querySelector<HTMLElement>('input, button:not(:disabled)')?.focus()
}
// With the list open Esc closes only the list, from a role chip, the button or the list; with it shut Esc closes the dialog.
function onEsc(e: KeyboardEvent) {
  if (!picking.value) return
  e.preventDefault()
  closePick()
}

function closePick() {
  picking.value = false
  pickFilter.value = ''
  add.value?.$el.focus()
}
async function member(group: Group, on: boolean) {
  const who = viewer.value!
  who.groups = on ? [...who.groups, group] : who.groups.filter((g) => g !== group)
  group.count += on ? 1 : -1
  picking.value = false
  pickFilter.value = ''
  record(t(on ? 'viewers.joined' : 'viewers.left', { name: group.name }))
  await nextTick()
  add.value?.$el.focus()
}
function checkIn() {
  const who = viewer.value!
  // A business day is added once.
  const days = backfilled.get(who.login) ?? new Set<string>()
  if (days.has(date.value)) return void toast.add(errorToast(t('viewers.alreadyAdded')))
  backfilled.set(who.login, days.add(date.value))
  const what = date.value === today() ? t('viewers.addToday') : t('viewers.addDay', { day: day() }) + ' '
  who.checkins++
  record(t('viewers.checkedIn', { what }))
  toast.add(successToast(t('viewers.checkedInDone', { what })))
}
function deduct() {
  const who = viewer.value!
  const n = Number(count.value)
  who.stamps -= n
  count.value = '1'
  record(t('viewers.deducted', { n }), reason.value.trim())
  reason.value = ''
  toast.add(successToast(t('viewers.deductedDone', { name: who.name, n, left: who.stamps })))
}
const markTest = () => record(t(viewer.value!.test ? 'viewers.markedTest' : 'viewers.unmarkedTest'))

function askRemove() {
  const who = viewer.value!
  confirm.value?.ask({
    title: t('viewers.deleteTitle', { name: who.name }),
    text: t('viewers.deleteText'),
    lines: [t('viewers.deleteGone'), t('viewers.deleteKept')],
    ok: t('viewers.deleteOk'),
    then: () => {
      dialog.value?.close()
      for (const g of who.groups) g.count--
      viewers.splice(viewers.indexOf(who), 1)
      toast.add(successToast(t('viewers.deletedDone', { name: who.name })))
      emit('removed')
    },
  })
}
</script>

<style scoped>
.viewer-dialog {
  /* One step toward the text colour from the dialog's own background: the same ramp as the main window's cards on its page,
     whichever theme (a light theme turns the surface scale around). */
  --tile: color-mix(in srgb, var(--p-text-color) 7%, var(--p-content-background));
  width: min(40rem, calc(100vw - 2rem));
}

.viewer-dialog[open] {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.75rem;
}

.head {
  --avatar-size: 3rem;
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.head h2,
h3 {
  margin: 0;
}

h3 {
  font-size: 0.875rem;
}

.roles {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem;
}

/* The × is small inside the chip; its hit area reaches past it without making the chip taller. */
.x {
  position: relative;
  width: 1rem;
  height: 1rem;
  min-height: 0;
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  line-height: 1;
  cursor: pointer;
}

.x::after {
  content: '';
  position: absolute;
  inset: -0.375rem;
}

.pick {
  display: grid;
  gap: 0.5rem;
  padding: 0.5rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--tile);
}

.options {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  max-height: 8rem;
  margin: 0;
  padding: 2px;
  overflow-y: auto;
  list-style: none;
}

.options li {
  min-width: 0;
  max-width: 100%;
}

/* The chip is the option: the button around it adds a + in front and the focus ring. */
.option {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  max-width: 100%;
  min-width: 0;
  padding: 0.125rem 0.25rem;
  border: 0;
  border-radius: 999px;
  background: none;
  color: var(--p-text-muted-color);
  font: inherit;
  font-size: 0.625rem;
  cursor: pointer;
}

.option:hover:not(:disabled) {
  color: var(--p-text-color);
}

.option:focus-visible {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 1px;
}

.option:disabled {
  opacity: 0.6;
  cursor: default;
}

.stats {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  gap: 0.5rem;
  margin: 0;
}

.stats div {
  display: grid;
  padding: 0.625rem 0.75rem;
  border-radius: 6px;
  background: var(--tile);
}

.stats dt {
  /* The muted colour is under 4.5:1 on the tile in one theme (mocha); a step lighter is enough in all. */
  color: var(--p-surface-300);
  font-size: 0.8125rem;
  word-break: keep-all;
}

.stats dd {
  margin: 0;
  font-size: 1.25rem;
  font-weight: 700;
}

@media (max-width: 600px) {
  .stats {
    grid-template-columns: repeat(2, 1fr);
  }
}

.adjust {
  display: grid;
  gap: 0.5rem;
  padding: 0.75rem;
  border-radius: 6px;
  background: var(--tile);
}

/* A date, a number and a text field read a few pixels apart; one height keeps the two primary buttons alike. */
.adjust div {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.adjust :deep(input),
.adjust :deep(button) {
  box-sizing: border-box;
  height: 2.5rem;
}

.count {
  width: 7rem;
}

.reason {
  flex: 1 1 10rem;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  align-items: center;
  gap: 0.5rem;
}

.test {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  margin-inline-end: auto;
}

.muted {
  color: var(--p-text-muted-color);
}

.pick .muted {
  color: var(--p-surface-300);
}

/* A viewer can have a hundred lines; the dialog keeps its height and the list scrolls. */
.vd-history {
  max-height: 11rem;
  overflow-y: auto;
}
</style>
