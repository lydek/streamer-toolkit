<template>
  <!-- 觀眾詳細: roles, totals, adding a check-in or deducting stamps by hand, and what was changed before. -->
  <AppDialog ref="dialog" class="sheet viewer-dialog" aria-labelledby="vd-title" @close="viewer = undefined">
    <template v-if="viewer">
      <div class="head">
        <ViewerAvatar :name="viewer.display_name" :url="viewer.avatar_url ?? undefined" />
        <div>
          <h2 id="vd-title" ref="title" tabindex="-1">{{ viewer.display_name }}</h2>
          <span class="muted copyable">{{ t('viewers.firstSeen', { login: viewer.login, date: new Date(viewer.first_seen_at).toLocaleDateString(locale) }) }}</span>
        </div>
      </div>
      <div class="roles">
        <RoleChip v-for="r in twitchRoles" :key="r" :kind="r" :name="t(`viewers.roles.${r}`)" />
        <RoleChip v-for="g in mine" :key="g.id" :name="g.name" :color="g.color">
          <button type="button" class="x" :aria-label="t('viewers.removeRole', { name: g.name })" :disabled="busy" @click="member(g.id, false)">×</button>
        </RoleChip>
        <RoleChip v-if="viewer.test" kind="test" :name="t('viewers.roles.test')" />
        <Button v-if="viewer.groups" ref="addGroup" :label="t('viewers.addRole')" icon="pi pi-plus" text size="small" aria-controls="vd-pick" :aria-expanded="picking" @click="picking = !picking" />
      </div>
      <div v-if="viewer.groups" v-show="picking" id="vd-pick" class="roles">
        <Button v-for="g in rest" :key="g.id" :label="g.name" severity="secondary" size="small" rounded :disabled="busy" @click="member(g.id, true)" />
        <span v-if="!rest.length" class="muted">{{ t(viewer.groups.length ? 'viewers.inAll' : 'viewers.noGroups') }}</span>
      </div>
      <dl v-if="viewer.checkin || viewer.counters.length" class="stats">
        <template v-if="viewer.checkin">
          <div><dt>{{ t('viewers.total') }}</dt><dd>{{ viewer.checkin.total }}</dd></div>
          <div><dt>{{ t('viewers.stamps') }}</dt><dd>{{ viewer.checkin.available }}</dd></div>
          <div><dt>{{ t('viewers.card') }}</dt><dd>{{ viewer.checkin.stamps }} / {{ viewer.checkin.card_slots }}</dd></div>
        </template>
        <div v-for="(c, i) in viewer.counters" :key="i"><dt>{{ c.name }}</dt><dd>{{ c.count }}</dd></div>
      </dl>
      <template v-if="viewer.checkin">
        <!-- The total itself is never edited: only a business day up to today can be added, once per day. -->
        <form class="adjust" @submit.prevent="checkIn">
          <h3>{{ t('viewers.backfill') }}</h3>
          <div>
            <InputText v-model="date" type="date" :max="viewer.checkin.business_day" required :aria-label="t('viewers.backfillDay')" />
            <Button type="submit" :label="dateLabel" :disabled="busy || !date" />
          </div>
        </form>
        <form class="adjust" @submit.prevent="deduct">
          <h3>{{ t('checkin.deduct.open') }}</h3>
          <div>
            <InputNumber v-model="amount" :min="1" :max="viewer.checkin.available" :use-grouping="false" class="count" :aria-label="t('checkin.deduct.amount')" />
            <InputText v-model="reason" class="reason" maxlength="100" autocomplete="off" :placeholder="t('checkin.deduct.reason')" :aria-label="t('checkin.deduct.reason')" />
            <Button type="submit" :label="t('checkin.deduct.confirm')" :disabled="busy || !viewer.checkin.available || !amount" />
          </div>
        </form>
      </template>
      <div>
        <h3>{{ t('viewers.history') }}</h3>
        <ViewerHistory :entries="viewer.history" />
      </div>
      <div class="sheet-actions buttons">
        <label class="test"><Checkbox :model-value="viewer.test" binary :disabled="busy" @update:model-value="markTest" />{{ t('viewers.roles.test') }}</label>
        <Button :label="t('viewers.delete')" severity="danger" text :disabled="busy" @click="askRemove" />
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
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { ApiError, type Schemas, api, client } from './api'
import FeatureConfirm from './FeatureConfirm.vue'
import RoleChip from './RoleChip.vue'
import { errorToast, successToast } from './toasts'
import ViewerAvatar from './ViewerAvatar.vue'
import ViewerHistory from './ViewerHistory.vue'

/** `changed`: something the viewer list shows may differ now; `removed`: the viewer left the list. */
const emit = defineEmits<{ changed: []; removed: [] }>()
const { t, locale } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const confirm = ref<InstanceType<typeof FeatureConfirm>>()
const title = ref<HTMLElement>()
const viewer = shallowRef<Schemas['ViewerDetails']>()
const date = ref('')
const amount = ref<number | null>(1)
const reason = ref('')
const busy = ref(false)
const picking = ref(false)
const addGroup = ref<{ $el: HTMLElement }>()

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const fail = (e: unknown) => toast.add(errorToast(message(e)))
const twitchRoles = computed(() => (['broadcaster', 'moderator', 'vip', 'subscriber'] as const).filter((r) => viewer.value?.[r]))
const mine = computed(() => viewer.value?.groups?.filter((g) => g.member) ?? [])
const rest = computed(() => viewer.value?.groups?.filter((g) => !g.member) ?? [])
// The button names the day: a wrong check-in cannot be removed.
const dateLabel = computed(() => {
  if (date.value && date.value === viewer.value?.checkin?.business_day) return t('viewers.addToday')
  return date.value ? t('viewers.addDay', { day: date.value.slice(5).replace('-', '/') }) : t('viewers.add')
})

const read = (id: string) => api(client.GET('/api/admin/viewers/{twitch_user_id}', { params: { path: { twitch_user_id: id } } }))

// Only the viewer asked for last is shown.
let opening = 0
async function open(id: string) {
  const mine = ++opening
  try {
    const found = await read(id)
    if (mine !== opening) return
    viewer.value = found
  } catch (e) {
    return void fail(e)
  }
  date.value = viewer.value.checkin?.business_day ?? ''
  amount.value = 1
  reason.value = ''
  picking.value = false
  await nextTick()
  dialog.value?.open()
  title.value?.focus()
}
defineExpose({ open })

/** Reads the viewer on screen again; does nothing once the dialog moved on. */
async function refresh(id: string) {
  const found = await read(id)
  if (viewer.value?.twitch_user_id === id) viewer.value = found
  return found
}

/** The check-in module's ID for them, made now for someone who never checked in. */
async function checkinId(v: Schemas['ViewerDetails']) {
  if (v.checkin?.viewer_id) return v.checkin.viewer_id
  return (await api(client.POST('/api/admin/viewers/{twitch_user_id}/checkin-viewer', { params: { path: { twitch_user_id: v.twitch_user_id } } }))).id
}

async function change(run: (v: Schemas['ViewerDetails']) => Promise<void>) {
  const v = viewer.value
  if (!v || busy.value) return
  busy.value = true
  try {
    await run(v)
  } catch (e) {
    fail(e)
  }
  // After a refusal too: the numbers may have moved meanwhile.
  try {
    await refresh(v.twitch_user_id)
    emit('changed')
  } catch (e) {
    fail(e)
  } finally {
    busy.value = false
  }
}

const checkIn = () =>
  change(async (v) => {
    const day = date.value
    // The business day may have turned over while the dialog was open: today is what the Host says now.
    const today = (await refresh(v.twitch_user_id)).checkin?.business_day
    const id = await checkinId(v)
    const { result } = await api(
      client.POST('/api/admin/checkin/viewers/{id}/check-ins', { params: { path: { id } }, body: { date: day === today ? null : day } }),
    )
    const shown = { name: v.display_name, date: day }
    toast.add(
      result === 'checked_in' ? successToast(t('checkin.page.registered', shown)) : { severity: 'info', summary: t('checkin.page.already', shown), life: 4000 },
    )
  })

async function member(groupId: string, on: boolean) {
  await change(async (v) => {
    const params = { path: { twitch_user_id: v.twitch_user_id, group_id: groupId } }
    const route = '/api/admin/viewers/{twitch_user_id}/groups/{group_id}'
    await api(on ? client.PUT(route, { params }) : client.DELETE(route, { params }))
    picking.value = false
  })
  await nextTick()
  // The button pressed is gone.
  addGroup.value?.$el.focus()
}

const markTest = (test: boolean) =>
  change(async (v) => {
    await api(client.PUT('/api/admin/viewers/{twitch_user_id}/test', { params: { path: { twitch_user_id: v.twitch_user_id } }, body: { test } }))
  })

function askRemove() {
  const v = viewer.value!
  confirm.value?.ask({
    title: t('viewers.deleteTitle', { name: v.display_name }),
    text: t('viewers.deleteText'),
    lines: [t('viewers.deleteGone'), t('viewers.deleteKept')],
    ok: t('viewers.deleteOk'),
    then: () => void remove(v),
  })
}

async function remove(v: Schemas['ViewerDetails']) {
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/viewers/{twitch_user_id}', { params: { path: { twitch_user_id: v.twitch_user_id } } }))
    dialog.value?.close()
    toast.add(successToast(t('viewers.deletedDone', { name: v.display_name })))
    emit('removed')
  } catch (e) {
    fail(e)
  } finally {
    busy.value = false
  }
}

const deduct = () =>
  change(async (v) => {
    const n = amount.value ?? 0
    const id = await checkinId(v)
    const { available } = await api(client.POST('/api/admin/checkin/viewers/{id}/deductions', { params: { path: { id } }, body: { amount: n, reason: reason.value } }))
    amount.value = 1
    reason.value = ''
    toast.add(successToast(t('checkin.deduct.done', { name: v.display_name, n, left: available })))
  })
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
  overflow-wrap: anywhere;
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

.count :deep(input) {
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
