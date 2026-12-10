<template>
  <!-- 虛擬形象 › an interaction: its name and 1 to 5 steps. 測試 sends the form as it is now, saved or not. -->
  <AppDialog ref="dialog" class="sheet vtp-dialog" aria-labelledby="vtp-title">
    <template v-if="!deleting">
      <h2 id="vtp-title">{{ t(editing ? 'avatar.editTitle' : 'avatar.addTitle') }}</h2>
      <form id="vtp-form" class="form-grid" @submit.prevent="submit">
        <div class="field span2">
          <label for="vtp-name">{{ t('avatar.name') }}</label>
          <InputText id="vtp-name" v-model="name" :maxlength="NAME_MAX" />
        </div>
        <div class="span2">
          <p id="vtp-steps" class="section-label">{{ t('avatar.steps') }}</p>
          <div class="vtp-steps" role="group" aria-labelledby="vtp-steps">
            <div v-for="(s, i) in steps" :key="s.key" class="vtp-step" role="group" :aria-label="t('avatar.stepLabel', { n: i + 1 })">
              <div class="field">
                <label :for="`vtp-${s.key}-act`">{{ t('avatar.field.act') }}</label>
                <Select
                  :model-value="s.form.act"
                  :input-id="`vtp-${s.key}-act`"
                  :options="actOptions"
                  option-label="label"
                  option-value="value"
                  append-to="self"
                  @update:model-value="s.form = withAct(s.form, $event)"
                />
              </div>
              <div v-if="choices(s.form.act).length" class="field">
                <label :for="`vtp-${s.key}-what`">{{ whatLabel(s.form.act) }}</label>
                <Select
                  v-model="s.form.what"
                  :input-id="`vtp-${s.key}-what`"
                  :options="whatOptions(s.form.act)"
                  option-label="label"
                  option-value="value"
                  append-to="self"
                />
              </div>
              <div v-if="isItems(s.form.act) && s.form.what === CUSTOM" class="field">
                <label :for="`vtp-${s.key}-idx`">{{ t('avatar.field.idx') }}</label>
                <InputNumber v-model="s.form.idx" :input-id="`vtp-${s.key}-idx`" :min="0" :max="ITEM_MAX" :use-grouping="false" />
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
                  <InputNumber v-model="s.form.n" :input-id="`vtp-${s.key}-n`" :min="1" :max="nMax(s.form)" :use-grouping="false" />
                  <span class="unit">{{ unit(s.form) }}</span>
                </div>
              </div>
              <div v-if="isItems(s.form.act)" class="field damage">
                <label :for="`vtp-${s.key}-damage`">{{ t('avatar.field.damage') }}</label>
                <InputNumber v-model="s.form.damage" :input-id="`vtp-${s.key}-damage`" :min="-DAMAGE_MAX" :max="DAMAGE_MAX" :use-grouping="false" />
              </div>
              <Button v-if="steps.length > 1" icon="pi pi-times" text class="remove" :aria-label="t('avatar.deleteStep', { n: i + 1 })" @click="removeStep(i)" />
            </div>
          </div>
          <Button v-if="steps.length < MAX_STEPS" id="vtp-add" :label="t('avatar.addStep')" icon="pi pi-plus" text @click="addStep" />
        </div>
      </form>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button v-if="editing" :label="t('avatar.delete')" icon="pi pi-trash" severity="danger" text class="delete" @click="deleting = true" />
        <Button v-if="running === key" :label="t('avatar.stop')" icon="pi pi-stop" severity="secondary" @click="stop" />
        <Button v-else :label="t('avatar.test')" icon="pi pi-play" severity="secondary" :disabled="!valid" @click="test" />
        <Button :label="t('avatar.save')" type="submit" form="vtp-form" :disabled="busy || !valid" />
        <Button :label="t('features.cancel')" text @click="dialog?.close()" />
      </div>
    </template>
    <template v-else>
      <h2 id="vtp-title">{{ t('avatar.deleteTitle', { name: editing?.name }) }}</h2>
      <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('avatar.delete')" severity="danger" autofocus @click="remove" />
        <Button :label="t('features.cancel')" text @click="deleting = false" />
      </div>
    </template>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { ApiError, type Schemas, api, client } from './api'
import {
  ACTS,
  type Act,
  CUSTOM,
  DAMAGE_MAX,
  ITEM_MAX,
  MAX_STEPS,
  NAME_MAX,
  type StepForm,
  blankStep,
  choices,
  isItems,
  isTimed,
  nMax,
  toForm,
  toStep,
  withAct,
} from './avatarSteps'
import { infoToast, successToast } from './toasts'

type Interaction = Schemas['InteractionBody']

defineProps<{ running?: string | null }>()
const emit = defineEmits<{ changed: [] }>()
const { t } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const editing = ref<Interaction>()
const deleting = ref(false)
const busy = ref(false)
const failed = ref('')
const name = ref('')
let nextKey = 0
const steps = ref<{ key: number; form: StepForm }[]>([])
/** The queue key of this dialog's tests: the interaction's ID, or `draft` while it is not saved. */
const key = computed(() => editing.value?.id ?? 'draft')

const actOptions = computed(() => ACTS.map((value) => ({ value, label: t(`avatar.act.${value}`) })))
const modeOptions = computed(() => (['once', 'for_seconds'] as const).map((value) => ({ value, label: t(`avatar.mode.${value}`) })))
function whatText(act: Act, what: string) {
  if (isItems(act)) return t(`avatar.item.${what}`)
  if (act === 'expression') return t(`avatar.face.${what}`)
  if (act === 'camera') return t('avatar.cameraN', { n: what })
  return t(`avatar.fx.${what}`)
}
const whatOptions = (act: Act) => choices(act).map((value) => ({ value, label: whatText(act, value) }))
const whatLabel = (act: Act) =>
  t(isItems(act) ? 'avatar.field.item' : act === 'expression' ? 'avatar.field.face' : act === 'camera' ? 'avatar.field.camera' : 'avatar.field.fx')
const amountLabel = (f: StepForm) => t(isTimed(f.act) ? 'avatar.field.reset' : f.mode === 'for_seconds' ? 'avatar.field.time' : 'avatar.field.amount')
const unit = (f: StepForm) => t(isTimed(f.act) ? 'avatar.unit.seconds' : f.mode === 'for_seconds' ? 'avatar.unit.perSecond' : 'avatar.unit.items')
function setMode(f: StepForm, mode: StepForm['mode']) {
  f.mode = mode
  f.n = Math.min(f.n, nMax(f))
}

const inRange = (n: unknown, min: number, max: number) => typeof n === 'number' && Number.isInteger(n) && n >= min && n <= max
const valid = computed(
  () =>
    name.value.trim() !== '' &&
    steps.value.every(({ form: f }) =>
      (!isItems(f.act) && !isTimed(f.act)) ||
      (inRange(f.n, 1, nMax(f)) && (isTimed(f.act) || (inRange(f.damage, -DAMAGE_MAX, DAMAGE_MAX) && (f.what !== CUSTOM || inRange(f.idx, 0, ITEM_MAX))))),
    ),
)
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

function open(i?: Interaction) {
  editing.value = i
  name.value = i?.name ?? ''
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

const body = () => ({ name: name.value, steps: steps.value.map((s) => toStep(s.form)) })

async function test() {
  failed.value = ''
  try {
    await api(client.POST('/api/admin/avatar/interactions/test', { body: { steps: body().steps, id: editing.value?.id } }))
    toast.add(successToast(t('avatar.sentDraft')))
  } catch (e) {
    failed.value = message(e)
  }
}

async function stop() {
  await api(client.POST('/api/admin/avatar/interactions/stop', { body: { key: key.value } })).catch(() => {})
  toast.add(infoToast(t('avatar.stoppedDraft')))
}

async function submit() {
  busy.value = true
  failed.value = ''
  try {
    const id = editing.value?.id
    await api(
      id
        ? client.PUT('/api/admin/avatar/interactions/{id}', { params: { path: { id } }, body: body() })
        : client.POST('/api/admin/avatar/interactions', { body: body() }),
    )
    dialog.value?.close()
    emit('changed')
  } catch (e) {
    failed.value = message(e)
  } finally {
    busy.value = false
  }
}

async function remove() {
  const id = editing.value!.id
  try {
    await api(client.DELETE('/api/admin/avatar/interactions/{id}', { params: { path: { id } } }))
    dialog.value?.close()
    emit('changed')
  } catch (e) {
    failed.value = message(e)
  }
}

defineExpose({ open })
</script>

<style scoped>
.vtp-dialog {
  width: min(48rem, calc(100vw - 2rem));
}

.vtp-steps {
  display: grid;
  gap: 0.5rem;
}

.vtp-step {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  align-items: end;
  padding: 0.75rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
}

.vtp-step .field {
  display: grid;
  gap: 0.25rem;
  margin: 0;
  flex: 1 1 8rem;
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
  gap: 0.375rem;
  align-items: center;
}

.amount-row :deep(.p-inputnumber-input) {
  max-width: 5rem;
}

.unit {
  white-space: nowrap;
}

.remove {
  margin-inline-start: auto;
}

.delete {
  margin-inline-end: auto;
}

.failed {
  color: var(--p-red-400);
}
</style>
