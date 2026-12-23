<template>
  <!-- 聊天機器人 › 定時訊息: messages posted on a timer while live, skipped when chat was too quiet. -->
  <FullPage :status="timersOn ? t('bot.timersOn', { n: timersOn }) : undefined">
    <div class="bot">
      <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="retry" />
      <section class="tbl-wrap" aria-labelledby="bot-timers">
        <ShownList ref="found" skip :items="timers" head-class="tbl-top" :label="t('shownList.search.timers')" :text="(tm) => `${tm.name} ${tm.message}`">
        <template #head>
          <h3 id="bot-timers" class="tbl-head">{{ t('bot.timers.heading') }}</h3>
        </template>
        <template #action>
          <Button ref="addButton" :label="t('bot.timers.add')" icon="pi pi-plus" :disabled="timers.length >= limits.bot.timersMax" @click="found?.reveal(), edit()" />
        </template>
        <template #default="{ items }">
        <BulkRows
          v-model:selected="picked"
          :items="items"
          :all="timers"
          :disable="(tm) => api(client.PUT('/api/admin/bot/timers/{id}', { params: { path: { id: tm.id } }, body: { ...body(tm), enabled: false } }))"
          :remove="(tm) => api(client.DELETE('/api/admin/bot/timers/{id}', { params: { path: { id: tm.id } } }))"
          :reload="load"
        />
        <p v-if="!loaded && !loadFailed">{{ t('app.loading') }}</p>
        <div v-else-if="loaded && !timers.length" class="empty"><i class="pi pi-clock" aria-hidden="true"></i><b>{{ t('bot.timers.empty') }}</b></div>
        <table v-if="timers.length" class="fixed-cols act-beside table">
          <thead>
            <tr>
              <th scope="col">
                <span class="pick">
                  <Checkbox
                    :model-value="items.length > 0 && items.every((x) => picked.has(x.id))"
                    :indeterminate="items.some((x) => picked.has(x.id)) && !items.every((x) => picked.has(x.id))"
                    binary
                    :aria-label="t('bulkRows.all')"
                    @update:model-value="(on: boolean) => pickAll(items, on)"
                  />
                  {{ t('bot.timers.name') }}
                </span>
              </th>
              <th scope="col">{{ t('bot.timers.message') }}</th>
              <th scope="col">{{ t('bot.timers.every') }}</th>
              <th scope="col">{{ t('bot.timers.minLines') }}</th>
              <th scope="col">{{ t('bot.timers.next') }}</th>
              <th scope="col" class="num">{{ t('bot.commands.enabled') }}</th>
              <th scope="col"><span class="sr-only">{{ t('bot.commands.actions') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="tm in items"
              :key="tm.id"
              v-memo="[tm.name, tm.message, tm.every_minutes, tm.min_chat_lines, switches.of(tm.id, tm.enabled), nextText(tm), picked.has(tm.id), saving === tm.id]"
              :data-timer="tm.id"
            >
              <th scope="row" :data-label="t('bot.timers.name')">
                <span class="pick">
                  <Checkbox :model-value="picked.has(tm.id)" binary :aria-label="t('bulkRows.pick', { name: tm.name })" @update:model-value="(on: boolean) => pick(tm.id, on)" />
                  {{ tm.name }}
                </span>
              </th>
              <td :data-label="t('bot.timers.message')" class="message">{{ tm.message }}</td>
              <td :data-label="t('bot.timers.every')" class="quiet">{{ t('bot.minutes', { n: tm.every_minutes }) }}</td>
              <td :data-label="t('bot.timers.minLines')" class="quiet to-end">{{ t('bot.timers.lines', { n: tm.min_chat_lines }) }}</td>
              <td :data-label="t('bot.timers.next')" class="quiet" data-next>{{ nextText(tm) }}</td>
              <td :data-label="t('bot.commands.enabled')" class="num">
                <ToggleSwitch
                  :model-value="switches.of(tm.id, tm.enabled)"
                  :disabled="saving === tm.id"
                  :aria-label="t('bot.timers.enableLabel', { name: tm.name })"
                  @update:model-value="(on: boolean) => toggle(tm, on)"
                />
              </td>
              <td class="num">
                <Button icon="pi pi-pencil" text :aria-label="t('bot.timers.editLabel', { name: tm.name })" @click="edit(tm)" />
              </td>
            </tr>
          </tbody>
        </table>
        <div class="tbl-foot">
          <span class="note">{{ t('bot.timers.note') }}</span>
        </div>
        </template>
        </ShownList>
      </section>
    </div>

    <AppDialog ref="dialog" class="sheet timer-dialog" aria-labelledby="timer-title" @close="reveal">
      <template v-if="!deleting">
        <h2 id="timer-title">{{ t(editing ? 'bot.timers.editTitle' : 'bot.timers.addTitle') }}</h2>
        <form id="timer-form" class="form-grid" @submit.prevent="submit">
          <div class="field span2">
            <label for="timer-name">{{ t('bot.timers.name') }}</label>
            <InputText id="timer-name" v-model="form.name" v-filled :maxlength="limits.bot.timerNameMax" />
          </div>
          <div class="field span2">
            <label for="timer-message">{{ t('bot.timers.message') }}</label>
            <Textarea id="timer-message" v-model="form.message" v-filled :maxlength="limits.chat.messageMax" rows="3" />
            <div class="var-row">
              <span>{{ t('bot.vars.insert') }}</span>
              <BotVarBar field="timer-message" :vars="TIMER_VARS" />
            </div>
            <BotReplyCheck :message="{ template: form.message }" />
          </div>
          <div class="field">
            <label for="timer-every">{{ t('bot.timers.every') }}</label>
            <Select v-model="form.every_minutes" input-id="timer-every" :aria-label="t('bot.timers.every')" :options="everyOptions" option-label="label" option-value="value" append-to="self" />
          </div>
          <div class="field">
            <label for="timer-lines">{{ t('bot.timers.minLines') }}</label>
            <Select v-model="form.min_chat_lines" input-id="timer-lines" :aria-label="t('bot.timers.minLines')" :options="lineOptions" option-label="label" option-value="value" append-to="self" />
          </div>
          <div class="field try-cell">
            <span id="timer-try" class="sr-only">{{ t('bot.try.run') }}</span>
            <BotTryIt :key="opened" :template="form.message" aria-labelledby="timer-try" role="group" />
          </div>
        </form>
        <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
        <div class="buttons sheet-actions">
          <Button v-if="editing" :label="t('bot.commands.delete')" icon="pi pi-trash" severity="danger" text class="delete" @click="ask(true)" />
          <Button :label="t('bot.commands.save')" type="submit" form="timer-form" :disabled="busy" />
          <Button :label="t('features.cancel')" text @click="dialog?.close()" />
        </div>
      </template>
      <template v-else>
        <h2 id="timer-title">{{ t('bot.timers.deleteTitle', { name: editing?.name }) }}</h2>
        <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
        <div class="buttons sheet-actions">
          <Button :label="t('bot.commands.delete')" severity="danger" :disabled="busy" @click="remove" />
          <Button :label="t('features.cancel')" text autofocus @click="ask(false)" />
        </div>
      </template>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import Textarea from 'openvue/textarea'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, reactive, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import BulkRows from '../../../src/admin/BulkRows.vue'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import ShownList from '../../../src/admin/ShownList.vue'
import { errorMessage } from '../../../src/i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import BotReplyCheck from '../../../src/admin/BotReplyCheck.vue'
import BotTryIt from '../../../src/admin/BotTryIt.vue'
import BotVarBar from '../../../src/admin/BotVarBar.vue'
import { TIMER_VARS } from '../../../src/admin/botVars'
import FullPage from '../../../src/admin/FullPage.vue'
import { errorToast } from '../../../src/admin/toasts'
import { revealFocus } from '../../../src/admin/revealFocus'
import { useSwitchValues } from '../../../src/admin/switchValues'
import { vFilled } from '../../../src/admin/validity'
import { EMPTY } from '../../../src/admin/units'
import limits from '../../../src/api/limits.json'
import { keepFocus, keepFocusWhile, nextRow } from '../../../src/admin/page'
import { latestOnly } from '../../../src/admin/latest'

type Timer = Schemas['BotTimerView']
type Body = Schemas['BotTimerBody']
// The next times move along while live.
const REFRESH_MS = 30_000
// The usual choices; the Host takes any value in its range.
const EVERY = [5, 10, 15, 30, 60]
const LINES = [3, 5, 10, 20]

const { t } = useI18n()
const found = useTemplateRef<{ reveal: (match?: (tm: Timer) => boolean) => void }>('found')
const toast = useToast()
const timers = ref<Timer[]>([])
const timersOn = computed(() => timers.value.filter((x) => x.enabled).length)
const loadFailed = ref('')
const busy = ref(false)
// The row whose save is under way: only its switch is greyed, so the other rows are not drawn again.
const saving = ref('')
keepFocusWhile(() => saving.value || busy.value)
const picked = ref(new Set<string>())
const pick = (id: string, on: boolean) => void (on ? picked.value.add(id) : picked.value.delete(id))
const pickAll = (rows: readonly { id: string }[], on: boolean) => rows.forEach((x) => pick(x.id, on))
const failed = ref('')
const dialog = ref<InstanceType<typeof AppDialog>>()
const addButton = ref<{ $el: HTMLElement }>()
const editing = ref<Timer>()
const deleting = ref(false)
// The timer just added, shown once the dialog has closed.
let added = ''
function reveal() {
  // Read before the reset: revealFocus looks the row up only after the next tick.
  const id = added
  added = ''
  if (!id) return
  found.value?.reveal((tm) => tm.id === id)
  void revealFocus(() => document.querySelector<HTMLElement>(`[data-timer="${id}"] td:last-child button`))
}
// The dialog stays open while its content swaps, so `autofocus` does not fire again: the confirmation opens on 取消, going back lands on 刪除.
function ask(on: boolean) {
  deleting.value = on
  void nextTick(() => document.querySelector<HTMLElement>(on ? '.timer-dialog [autofocus]' : '.timer-dialog .delete')?.focus())
}
// 試試看 starts afresh each time the dialog opens.
const opened = ref(0)
const blank = (): Body => ({ name: '', message: '', every_minutes: 15, min_chat_lines: 10, enabled: true })
const form = reactive<Body>(blank())

/** The presets, plus the saved value when it is none of them, so saving keeps it. */
const choices = (presets: number[], saved: number | undefined) =>
  saved === undefined || presets.includes(saved) ? presets : [...presets, saved].sort((a, b) => a - b)
const everyOptions = computed(() =>
  choices(EVERY, editing.value?.every_minutes).map((value) => ({ value, label: value === 60 ? t('bot.timers.hour') : t('bot.minutes', { n: value }) })),
)
const lineOptions = computed(() => choices(LINES, editing.value?.min_chat_lines).map((value) => ({ value, label: t('bot.timers.lines', { n: value }) })))

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const body = (tm: Timer): Body => ({
  name: tm.name,
  message: tm.message,
  every_minutes: tm.every_minutes,
  min_chat_lines: tm.min_chat_lines,
  enabled: tm.enabled,
})

function nextText(tm: Timer) {
  if (!tm.enabled) return EMPTY
  if (!tm.next_at) return t('bot.timers.offline')
  const minutes = Math.max(0, Math.round((Date.parse(tm.next_at) - Date.now()) / 60_000))
  return minutes ? t('bot.timers.inMinutes', { n: minutes }) : t('bot.timers.soon')
}

const loaded = ref(false)
const load = latestOnly(
  () => api(client.GET('/api/admin/bot/timers')),
  (list) => {
    timers.value = list
    loaded.value = true
    loadFailed.value = ''
  },
)
/** Also after a write: a list that cannot be read again says so itself, and never that the write failed. */
const retry = () => load().catch((e: unknown) => (loadFailed.value = message(e)))

function edit(tm?: Timer) {
  editing.value = tm
  Object.assign(form, tm ? body(tm) : blank())
  deleting.value = false
  failed.value = ''
  opened.value++
  dialog.value!.open()
}

/** `same`: whether the dialog it was sent from is still on screen; a row's own switch has none. */
async function save(id: string | undefined, next: Body, same = () => false) {
  busy.value = true
  saving.value = id ?? ''
  failed.value = ''
  try {
    const saved = await api(
      id
        ? client.PUT('/api/admin/bot/timers/{id}', { params: { path: { id } }, body: next })
        : client.POST('/api/admin/bot/timers', { body: next }),
    )
    await retry()
    if (!id) added = saved.id
    return true
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
    return false
  } finally {
    busy.value = false
    saving.value = ''
  }
}

const switches = useSwitchValues()
// A click while another row saves is ignored; the switch goes back to what is stored.
const toggle = (tm: Timer, on: boolean) => switches.click(tm.id, on, async () => void (!busy.value && (await save(tm.id, { ...body(tm), enabled: on }))))

async function submit() {
  const same = dialog.value!.session()
  const id = editing.value?.id
  // The switch may have been changed since the dialog opened.
  const enabled = timers.value.find((tm) => tm.id === id)?.enabled ?? form.enabled
  if (!(await save(id, { ...form, enabled }, same))) return
  if (same()) dialog.value?.close()
  else reveal()
}

async function remove() {
  const id = editing.value!.id
  const same = dialog.value!.session()
  const next = nextRow('[data-timer]', document.querySelector(`[data-timer="${id}"]`))
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/bot/timers/{id}', { params: { path: { id } } }))
    if (same()) dialog.value?.close()
    await retry()
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
  await keepFocus(() => next()?.querySelector<HTMLElement>('td:last-child button') ?? addButton.value?.$el)
}

void retry()
const refresh = window.setInterval(() => void load().catch(() => {}), REFRESH_MS)
onBeforeUnmount(() => window.clearInterval(refresh))
</script>

<style scoped>
.bot {
  max-width: 72rem;
}

.pick {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
}

.message {
  min-width: 8rem;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.quiet {
  color: var(--p-text-muted-color);
}

.num {
  text-align: end;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* The old prototype's narrow card: the name under its label and the message across the card. */
@container view (max-width: 45rem) {
  th[data-label]::before {
    content: attr(data-label);
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }

  .table tbody .message {
    grid-column: 1 / -1;
  }
}

.tbl-foot .note {
  font-size: 0.875rem;
}

.timer-dialog {
  width: min(38rem, calc(100vw - 2rem));
}

/* Room between 試試看 and the dialog's buttons below it. */
.timer-dialog .sheet-actions {
  margin-top: 1rem;
}

.var-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem 0.625rem;
  margin-top: 0.375rem;
}

.var-row > span {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.var-row :deep(.var-bar) {
  margin-top: 0;
}

/* 試試看 sits on the selects' line, as in the old prototype. */
.form-grid .try-cell {
  align-self: end;
}

.try-cell :deep(.try) {
  gap: 0;
}

.try-cell :deep(.out:not(:empty)) {
  margin-top: 0.5rem;
}

.delete {
  margin-inline-end: auto;
}

.failed {
  color: var(--p-red-400);
}

.fixed-cols thead th:nth-child(1) {
  width: 12rem;
}

.fixed-cols thead th:nth-child(3) {
  width: 6rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 7rem;
}

.fixed-cols thead th:nth-child(5) {
  width: 6.5rem;
}

.fixed-cols thead th:nth-child(6) {
  width: 5rem;
}

.fixed-cols thead th:nth-child(7) {
  width: 4rem;
}
</style>
