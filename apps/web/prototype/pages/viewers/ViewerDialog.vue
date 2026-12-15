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
      <div class="roles">
        <RoleChip v-if="viewer.twitch" :kind="viewer.twitch" :name="t(`viewers.roles.${viewer.twitch}`)" />
        <RoleChip v-for="g in viewer.groups" :key="g.name" :name="g.name" :color="g.color">
          <button type="button" class="x" :aria-label="t('viewers.removeRole', { name: g.name })" @click="member(g, false)">×</button>
        </RoleChip>
        <RoleChip v-if="viewer.test" kind="test" :name="t('viewers.roles.test')" />
        <Button ref="add" :label="t('viewers.addRole')" icon="pi pi-plus" text size="small" aria-controls="vd-pick" :aria-expanded="picking" @click="picking = !picking" />
      </div>
      <div v-show="picking" id="vd-pick" class="roles">
        <Button v-for="g in rest" :key="g.name" :label="g.name" severity="secondary" size="small" rounded @click="member(g, true)" />
        <span v-if="!rest.length" class="muted">{{ t(groups.length ? 'viewers.inAll' : 'viewers.noGroups') }}</span>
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
        <AuditList :entries="audit.filter((a) => a.who === viewer!.name)" />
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
import { computed, nextTick, reactive, ref } from 'vue'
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
const date = ref('')
const count = ref('1')
const reason = ref('')
const said = ref('')
// The days added by hand in this session, per viewer (login).
const backfilled = reactive(new Map<string, Set<string>>())

const today = () => new Date().toLocaleDateString('sv')
const day = () => date.value.slice(5).replace('-', '/')
const rest = computed(() => groups.filter((g) => !viewer.value?.groups.includes(g)))
// The button names the day: a wrong check-in cannot be removed.
const dateLabel = computed(() => (date.value === today() ? t('viewers.addToday') : date.value ? t('viewers.addDay', { day: day() }) : t('viewers.add')))

async function open(who: Viewer) {
  viewer.value = who
  picking.value = false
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
async function member(group: Group, on: boolean) {
  const who = viewer.value!
  who.groups = on ? [...who.groups, group] : who.groups.filter((g) => g !== group)
  group.count += on ? 1 : -1
  picking.value = false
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

.x {
  width: 1.5rem;
  height: 1.5rem;
  min-height: 0;
  margin: -0.25rem -0.5rem -0.25rem -0.25rem;
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  cursor: pointer;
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
</style>
