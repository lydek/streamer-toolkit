<template>
  <li class="counter ctr-row">
    <div class="ctr-line">
      <div class="ctr-meta">
        <b class="ctr-name">{{ name.value.value }}</b>
        <span class="muted">
          <template v-if="command.value.value">!{{ command.value.value }} · </template>
          {{ t(perStream.value.value ? 'counter.perStream' : 'counter.keepAcrossStreams') }}
        </span>
      </div>

      <output class="value ctr-num" :aria-label="name.value.value">{{ value }}</output>

      <div class="ctr-act">
        <Button
          icon="pi pi-minus"
          size="small"
          severity="secondary"
          :aria-label="t('counter.minusOneFor', { name: name.value.value })"
          @click="emit('add', -1)"
        />
        <Button :label="t('counter.plusOne')" icon="pi pi-plus" size="small" :aria-label="t('counter.plusOneFor', { name: name.value.value })" @click="emit('add', 1)" />
        <Button :label="t('counter.reset')" text size="small" @click="emit('reset')" />
      </div>

      <div class="ctr-tools">
        <Button
          ref="editButton"
          icon="pi pi-pencil"
          text
          size="small"
          :aria-label="t('counter.editFor', { name: name.value.value })"
          :aria-expanded="editing"
          :aria-controls="`counter-edit-${counter.id}`"
          @click="toggleEdit"
        />
        <Button
          ref="deleteButton"
          icon="pi pi-trash"
          text
          size="small"
          severity="danger"
          :aria-label="t('counter.deleteFor', { name: name.value.value })"
          @click="ask"
        />
      </div>
    </div>

    <div v-show="editing" :id="`counter-edit-${counter.id}`" class="edit-box" @keydown.esc.capture="closeEdit">
      <div class="field">
        <label :for="`counter-name-${counter.id}`">{{ t('counter.name') }}</label>
        <InputText
          :id="`counter-name-${counter.id}`"
          ref="nameInput"
          v-model="name.value.value"
          autocomplete="off"
          :maxlength="limits.names.labelMax"
          @keydown.enter="name.commit()"
          @blur="name.commit()"
        />
      </div>
      <div class="field">
        <label :for="`counter-command-${counter.id}`">{{ t('counter.command') }}</label>
        <span class="command">
          <span aria-hidden="true">!</span>
          <InputText
            :id="`counter-command-${counter.id}`"
            v-model="command.value.value"
            autocomplete="off"
            @keydown.enter="commitCommand"
            @blur="commitCommand"
          />
        </span>
      </div>
      <div class="field">
        <label :id="`counter-allowed-${counter.id}`">{{ t('commands.allowed.label') }}</label>
        <Select
          v-model="allowed.value.value"
          :options="allowedOptions"
          option-label="label"
          option-value="value"
          :aria-labelledby="`counter-allowed-${counter.id}`"
          @update:model-value="allowed.commit()"
        />
      </div>
      <span class="choice">
        <Checkbox
          v-model="perStream.value.value"
          :input-id="`counter-per-stream-${counter.id}`"
          binary
          @update:model-value="perStream.commit()"
        />
        <label :for="`counter-per-stream-${counter.id}`">{{ t('counter.perStream') }}</label>
      </span>
    </div>

    <div v-if="confirming" class="confirm" role="group" :aria-label="t('counter.delete')" @keydown.esc.prevent.stop="cancel">
      <p>{{ t('counter.deleteNote') }}</p>
      <div class="buttons">
        <Button :label="t('counter.confirmDelete')" severity="danger" :disabled="busy" @click="remove" />
        <Button ref="cancelButton" :label="t('counter.cancel')" text @click="cancel" />
      </div>
    </div>
  </li>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from '../../../src/admin/api'
import { settingQueue, useDrawerSetting } from '../../../src/admin/drawer'
import limits from '../../../src/api/limits.json'

const props = defineProps<{
  counter: Schemas['CounterBody']
  /** The live value, newer than the one loaded with the list. */
  value: number
  // What follows a request is a prop, not an emit: Vue drops the emits of a row unmounted while the request is out.
  /** The counter as the Host saved it, so the page searches the current name and command. */
  onSaved: (counter: Schemas['CounterBody']) => unknown
  onDeleted: (counter: Schemas['CounterBody']) => unknown
  onError: (error: unknown) => unknown
}>()
const emit = defineEmits<{ add: [delta: 1 | -1]; reset: [] }>()
const { t } = useI18n()

// PUT takes every setting, so each save sends the others as last saved.
let saved = { ...props.counter }
async function put(patch: Partial<Schemas['CounterInput']>) {
  const { name, command, allowed, per_stream } = { ...saved, ...patch }
  saved = await api(
    client.PUT('/api/admin/counters/{id}', {
      params: { path: { id: props.counter.id } },
      body: { name, command, allowed, per_stream },
    }),
  )
  props.onSaved(saved)
}
const queue = settingQueue()
const name = useDrawerSetting(ref(props.counter.name), (v) => put({ name: v }), queue)
const command = useDrawerSetting(ref(props.counter.command), (v) => put({ command: v }), queue)
// The "!" is shown in front of the field, so a typed one is dropped (the Host drops it too).
function commitCommand() {
  command.value.value = command.value.value.trim().replace(/^!/, '')
  void command.commit()
}
const allowed = useDrawerSetting(ref(props.counter.allowed), (v) => put({ allowed: v }), queue)
const perStream = useDrawerSetting(ref(props.counter.per_stream), (v) => put({ per_stream: v }), queue)
const allowedOptions = computed(() =>
  (['everyone', 'subscriber', 'vip', 'moderator'] as const).map((value) => ({ value, label: t(`commands.allowed.${value}`) })),
)

const editing = ref(false)
const editButton = ref<{ $el: HTMLElement }>()
const nameInput = useTemplateRef<{ $el: HTMLElement }>('nameInput')
// Esc closes the box (what was typed saves on blur) unless it only closes an open list. Captured: a closed Select still stops the key.
async function closeEdit(e: KeyboardEvent) {
  if ((e.target as HTMLElement).getAttribute('aria-expanded') === 'true') return
  editing.value = false
  await nextTick()
  editButton.value?.$el.focus()
}
async function toggleEdit() {
  editing.value = !editing.value
  if (editing.value) {
    await nextTick()
    nameInput.value?.$el.focus()
  }
}
const confirming = ref(false)
const busy = ref(false)
const deleteButton = ref<{ $el: HTMLElement }>()
const cancelButton = ref<{ $el: HTMLElement }>()
// A stray Enter must not delete: the focus starts on 取消.
async function ask() {
  confirming.value = true
  await nextTick()
  cancelButton.value?.$el.focus()
}
async function cancel() {
  confirming.value = false
  await nextTick()
  deleteButton.value?.$el.focus()
}
async function remove() {
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/counters/{id}', { params: { path: { id: props.counter.id } } }))
    props.onDeleted(props.counter)
  } catch (e) {
    props.onError(e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.ctr-row {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
  padding: 0.375rem 0.75rem;
}

.ctr-row + .ctr-row {
  border-top: 1px solid var(--p-surface-800);
}

.ctr-line {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
}

.ctr-meta {
  display: flex;
  flex-direction: column;
  flex: 1 1 8rem;
  min-width: 0;
  line-height: 1.3;
}

.ctr-name {
  font-size: 1rem;
  overflow-wrap: anywhere;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}

.ctr-num {
  min-width: 2.5rem;
  text-align: right;
  font-size: 1.25rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.ctr-tools {
  display: flex;
  align-items: center;
  gap: 0.125rem;
}

/* Delete stands apart from the button before it, so a near miss does not land on it. */
.ctr-tools > :last-child {
  margin-inline-start: 12px;
}

.ctr-act {
  display: flex;
  align-items: center;
  gap: 0.375rem;
}

.edit-box {
  display: flex;
  flex-direction: column;
  gap: 0.625rem;
  padding: 0.75rem 0 0.5rem;
  border-top: 1px solid var(--p-surface-800);
}

.field {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  min-width: 0;
}

.field :deep(.p-inputtext),
.field :deep(.p-select) {
  width: 100%;
}

.command,
.choice,
.buttons {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.confirm {
  padding: 0.5rem 0 0.25rem;
  border-top: 1px solid var(--p-surface-800);
}

.confirm p {
  margin: 0 0 0.5rem;
}
</style>
