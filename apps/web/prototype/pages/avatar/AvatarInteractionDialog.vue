<template>
  <!-- 虛擬形象 › an interaction: its name, 1 to 5 steps and what starts it. 測試 sends the form as it is now, saved or not. -->
  <AppDialog ref="dialog" data-fields class="sheet vtp-dialog" aria-labelledby="vtp-title" @close="announce">
    <template v-if="!deleting">
      <h2 id="vtp-title">{{ t(editing ? 'avatar.editTitle' : 'avatar.addTitle') }}</h2>
      <form id="vtp-form" class="form-grid" @submit.prevent="submit">
        <div class="field span2">
          <label for="vtp-name">{{ t('avatar.name') }}</label>
          <InputText id="vtp-name" v-model="name" v-filled :maxlength="limits.avatar.nameMax" />
        </div>
        <div class="span2">
          <p id="vtp-steps" class="section-label">{{ t('avatar.steps', { max: limits.avatar.stepsMax }) }}</p>
          <div class="vtp-steps" role="group" aria-labelledby="vtp-steps">
            <div v-for="(s, i) in steps" :key="s.key" class="vtp-step" role="group" :aria-label="t('avatar.stepLabel', { n: i + 1 })">
              <div class="field">
                <label :for="`vtp-${s.key}-act`">{{ t('avatar.field.act') }}</label>
                <Select
                  :model-value="s.form.act"
                  :input-id="`vtp-${s.key}-act`"
                  :aria-label="t('avatar.field.act')"
                  :options="actOptions"
                  option-label="label"
                  option-value="value"
                  append-to="self"
                  :filter="actOptions.length > 15"
                  @update:model-value="s.form = withAct(s.form, $event)"
                />
              </div>
              <div v-if="choices(s.form.act).length" class="field">
                <label :for="`vtp-${s.key}-what`">{{ whatLabel(s.form.act) }}</label>
                <Select
                  v-model="s.form.what"
                  :input-id="`vtp-${s.key}-what`"
                  :aria-label="whatLabel(s.form.act)"
                  :options="whatOptions(s.form.act)"
                  option-label="label"
                  option-value="value"
                  append-to="self"
                  :filter="whatOptions(s.form.act).length > 15"
                />
              </div>
              <div v-if="isItems(s.form.act) && s.form.what === CUSTOM" class="field">
                <label :for="`vtp-${s.key}-idx`">{{ t('avatar.field.idx') }}</label>
                <InputNumber v-model="s.form.idx" v-bind="{ required: true }" :input-id="`vtp-${s.key}-idx`" :min="0" :max="limits.avatar.itemMax" :use-grouping="false" :max-fraction-digits="0" />
              </div>
              <div v-if="isItems(s.form.act) || isTimed(s.form.act)" class="field amount">
                <label :for="`vtp-${s.key}-n`">{{ amountLabel(s.form) }}</label>
                <div class="amount-row">
                  <Select
                    v-if="isItems(s.form.act)"
                    :model-value="s.form.mode"
                    :aria-label="t('avatar.field.mode')"
                    :options="modeOptions"
                    option-label="label"
                    option-value="value"
                    append-to="self"
                    @update:model-value="setMode(s.form, $event)"
                  />
                  <span class="num">
                    <InputNumber v-model="s.form.n" v-bind="{ required: true }" :input-id="`vtp-${s.key}-n`" :min="1" :max="nMax(s.form)" :use-grouping="false" :max-fraction-digits="0" />
                    <span class="unit">{{ unit(s.form) }}</span>
                  </span>
                  <span v-if="isItems(s.form.act) && s.form.mode === 'for_seconds'" class="num">
                    <span class="unit">{{ t('avatar.unit.each') }}</span>
                    <InputNumber v-model="s.form.perSecond" v-bind="{ required: true }" :input-id="`vtp-${s.key}-rate`" :aria-label="t('avatar.field.perSecond')" :min="1" :max="perSecondMax(s.form)" :use-grouping="false" :max-fraction-digits="0" />
                    <span class="unit">{{ t('avatar.unit.items') }}</span>
                  </span>
                </div>
              </div>
              <div v-if="isItems(s.form.act)" class="field damage">
                <label :for="`vtp-${s.key}-damage`">{{ t('avatar.field.damage') }}</label>
                <InputNumber v-model="s.form.damage" v-bind="{ required: true }" :input-id="`vtp-${s.key}-damage`" :min="-limits.avatar.damageMax" :max="limits.avatar.damageMax" :use-grouping="false" :max-fraction-digits="0" />
              </div>
              <Button v-if="steps.length > 1" icon="pi pi-times" text class="remove" :aria-label="t('avatar.deleteStep', { n: i + 1 })" @click="removeStep(i)" />
            </div>
          </div>
          <Button v-if="steps.length < limits.avatar.stepsMax" id="vtp-add" :label="t('avatar.addStep')" icon="pi pi-plus" text @click="addStep" />
        </div>
        <fieldset class="vtp-on span2">
          <legend class="section-label">{{ t('avatar.triggers') }}</legend>
          <span v-for="e in EVENTS" :key="e" class="check">
            <Checkbox :model-value="events.includes(e)" binary :input-id="`vtp-on-${e}`" @update:model-value="(on: boolean) => toggle(e, on)" />
            <label :for="`vtp-on-${e}`">{{ t(`avatar.on.${e}`) }}</label>
          </span>
        </fieldset>
        <div class="field span2">
          <label for="vtp-reward">{{ t('avatar.reward') }}</label>
          <Select v-model="reward" input-id="vtp-reward" :aria-label="t('avatar.reward')" :options="rewardOptions" option-label="label" option-value="value" append-to="self" :filter="rewardOptions.length > 15" />
        </div>
      </form>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button v-if="editing" :label="t('avatar.delete')" icon="pi pi-trash" severity="danger" text class="delete" @click="ask(true)" />
        <Button v-if="running === key" :label="t('avatar.stop')" icon="pi pi-stop-circle" severity="secondary" @click="stop" />
        <Button v-else :label="t('avatar.test')" icon="pi pi-play" severity="secondary" @click="filled($event) && test()" />
        <Button :label="t('features.cancel')" text @click="dialog?.close()" />
        <Button :label="t('avatar.save')" type="submit" form="vtp-form" :disabled="busy" />
      </div>
    </template>
    <template v-else>
      <h2 id="vtp-title">{{ t('avatar.deleteTitle', { name: editing?.name }) }}</h2>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('features.cancel')" text autofocus @click="ask(false)" />
        <Button :label="t('avatar.delete')" severity="danger" :disabled="busy" @click="remove" />
      </div>
    </template>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import {
  ACTS,
  type Act,
  CUSTOM,
  EVENTS,
  type Event,
  type StepForm,
  blankStep,
  choices,
  hurts,
  isItems,
  isTimed,
  nMax,
  perSecondMax,
  toForm,
  toStep,
  type Trigger,
  withAct,
} from '../../../src/admin/avatarSteps'
import { keepFocusWhile } from '../../../src/admin/page'
import { errorToast, infoToast, successToast } from '../../../src/admin/toasts'
import { filled, vFilled } from '../../../src/admin/validity'
import limits from '../../../src/api/limits.json'

type Interaction = Schemas['InteractionBody']

defineProps<{ running?: string | null }>()
const emit = defineEmits<{ changed: []; added: [id: string]; removed: [id: string] }>()
// A new interaction is announced once the dialog has closed and given focus back, so the page can move focus to its row.
let added = ''
function announce() {
  if (added) emit('added', added)
  added = ''
}
const { t } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const editing = ref<Interaction>()
const deleting = ref(false)
const busy = ref(false)
keepFocusWhile(() => busy.value)
const failed = ref('')
const name = ref('')
let nextKey = 0
const steps = ref<{ key: number; form: StepForm }[]>([])
const events = ref<Event[]>([])
// No reward: not null or '', which OpenVue's Select shows as nothing picked. Twitch reward IDs are UUIDs.
const NONE = 'none'
const reward = ref(NONE)
const rewards = shallowRef<Schemas['ChannelReward'][]>([])
/** The reward saved with the interaction: listed by the title stored with it when Twitch cannot list it. */
const saved = ref<Extract<Trigger, { kind: 'reward' }>>()
/** The queue key of this dialog's tests: the interaction's ID, or `draft` while it is not saved. */
const key = computed(() => editing.value?.id ?? 'draft')

const actOptions = computed(() => ACTS.map((value) => ({ value, label: t(`avatar.act.${value}`) })))
const modeOptions = computed(() => (['once', 'for_seconds'] as const).map((value) => ({ value, label: t(`avatar.mode.${value}`) })))
// The dialog stays open while its content swaps, so `autofocus` does not fire again: the confirmation opens on 取消, going back lands on 刪除.
function ask(on: boolean) {
  deleting.value = on
  void nextTick(() => document.querySelector<HTMLElement>(on ? '.vtp-dialog [autofocus]' : '.vtp-dialog .delete')?.focus())
}

function whatText(act: Act, what: string) {
  if (isItems(act)) return t(`avatar.item.${what}`)
  if (act === 'expression') return t(`avatar.face.${what}`)
  if (act === 'camera') return t('avatar.cameraN', { n: what })
  return t(`avatar.fx.${what}`)
}
const rewardOptions = computed(() => {
  const options = [
    { value: NONE, label: t('avatar.noReward') },
    ...rewards.value.map((r) => ({ value: r.id, label: t('avatar.rewardCost', { title: r.title, cost: r.cost }) })),
  ]
  const s = saved.value
  if (s && !rewards.value.some((r) => r.id === s.reward_id)) options.push({ value: s.reward_id, label: s.title })
  return options
})
function toggle(e: Event, on: boolean) {
  events.value = on ? [...events.value, e] : events.value.filter((x) => x !== e)
}
const whatOptions = (act: Act) => choices(act).map((value) => ({ value, label: whatText(act, value) }))
const whatLabel = (act: Act) =>
  t(isItems(act) ? 'avatar.field.item' : act === 'expression' ? 'avatar.field.face' : act === 'camera' ? 'avatar.field.camera' : 'avatar.field.fx')
const amountLabel = (f: StepForm) => t(isTimed(f.act) ? 'avatar.field.reset' : f.mode === 'for_seconds' ? 'avatar.field.time' : 'avatar.field.amount')
const unit = (f: StepForm) => t(isTimed(f.act) || f.mode === 'for_seconds' ? 'avatar.unit.seconds' : 'avatar.unit.items')
function setMode(f: StepForm, mode: StepForm['mode']) {
  f.mode = mode
  f.perSecond = Math.min(f.perSecond, perSecondMax(f))
  f.n = Math.min(f.n, nMax(f))
}

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

function open(i?: Interaction) {
  editing.value = i
  name.value = i?.name ?? ''
  events.value = (i?.triggers ?? []).flatMap((x) => (x.kind === 'reward' ? [] : [x.kind]))
  saved.value = i?.triggers.find((x) => x.kind === 'reward')
  reward.value = saved.value?.reward_id ?? NONE
  // Without the scope to read them, only the saved reward shows.
  api(client.GET('/api/admin/rewards')).then(
    (list) => (rewards.value = list),
    () => {},
  )
  steps.value = (i ? i.steps.map(toForm) : [{ ...blankStep(), what: 'random', n: 3 }]).map((form) => ({ key: nextKey++, form }))
  deleting.value = false
  failed.value = ''
  dialog.value!.open()
}

function addStep() {
  const k = nextKey++
  steps.value.push({ key: k, form: blankStep() })
  void nextTick(() => document.getElementById(`vtp-${k}-act`)?.focus())
}

function removeStep(i: number) {
  steps.value.splice(i, 1)
  const next = steps.value[Math.min(i, steps.value.length - 1)]
  void nextTick(() => document.getElementById(`vtp-${next?.key}-act`)?.focus())
}

function triggers(): Trigger[] {
  const out: Trigger[] = EVENTS.filter((e) => events.value.includes(e)).map((kind) => ({ kind }))
  if (reward.value !== NONE) {
    const title = rewards.value.find((r) => r.id === reward.value)?.title ?? saved.value?.title ?? reward.value
    out.push({ kind: 'reward', reward_id: reward.value, title })
  }
  return out
}

const body = () => ({ name: name.value, steps: steps.value.map((s) => toStep(s.form)), triggers: triggers() })

async function test() {
  failed.value = ''
  const same = dialog.value!.session()
  try {
    await api(client.POST('/api/admin/avatar/interactions/test', { body: { steps: body().steps, id: editing.value?.id } }))
    toast.add(successToast(t('avatar.sentDraft')))
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  }
}

async function stop() {
  await api(client.POST('/api/admin/avatar/interactions/stop', { body: { key: key.value } })).catch(() => {})
  toast.add(infoToast(t('avatar.stoppedDraft')))
}

async function submit() {
  failed.value = ''
  if (events.value.includes('health_zero') && hurts(steps.value.map((s) => s.form))) {
    failed.value = t('avatar.healthHurts')
    return
  }
  busy.value = true
  const same = dialog.value!.session()
  try {
    const id = editing.value?.id
    const saved = await api(
      id
        ? client.PUT('/api/admin/avatar/interactions/{id}', { params: { path: { id } }, body: body() })
        : client.POST('/api/admin/avatar/interactions', { body: body() }),
    )
    if (!id) added = saved?.id ?? ''
    if (same()) dialog.value?.close()
    else announce()
    // A new interaction is loaded by the page's @added handler, which also brings it into view.
    if (id) emit('changed')
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}

async function remove() {
  const id = editing.value!.id
  const same = dialog.value!.session()
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/avatar/interactions/{id}', { params: { path: { id } } }))
    if (same()) dialog.value?.close()
    emit('removed', id)
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}

defineExpose({ open })
</script>

<style scoped>
.vtp-dialog {
  width: min(38rem, calc(100vw - 2rem));
}

.vtp-steps {
  display: grid;
  gap: 0.5rem;
}

/* Labels share one line and the controls under them another: `start`, so a wrapped amount row does not push the
   shorter fields down. */
.vtp-step {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  align-items: start;
  padding: 0.75rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
}

.vtp-step .field {
  display: grid;
  gap: 0.25rem;
  margin: 0;
  flex: 1 1 12rem;
  min-width: 0;
}

.vtp-step .field > label,
.section-label {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.section-label {
  margin: 0 0 0.25rem;
}

.vtp-step .amount {
  flex: 2 1 17rem;
}

.vtp-step .damage {
  flex: 0 1 5.5rem;
}

.amount-row {
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem 0.75rem;
  align-items: center;
}

/* A number with its unit stays on one line, so a wrapped row breaks between the groups. */
.num {
  display: inline-flex;
  gap: 0.375rem;
  align-items: center;
  white-space: nowrap;
}

.amount-row :deep(.p-inputnumber),
.amount-row :deep(.p-inputnumber-input) {
  width: 5rem;
}

.amount-row :deep(.p-select) {
  flex: none;
  width: 7rem;
}

.remove {
  align-self: end;
  margin-inline-start: auto;
}

.vtp-on {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(9rem, 1fr));
  gap: 0.5rem 1rem;
  margin: 0;
  padding: 0;
  border: 0;
}

.vtp-on legend {
  padding: 0;
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
}

.sheet-actions {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-block-start: 0.75rem;
}

.delete {
  margin-inline-end: auto;
}

.failed {
  color: var(--p-red-400);
}
</style>
