<template>
  <!-- 新增／編輯組合 (prototype dlg-jpset), and its delete confirmation. -->
  <AppDialog ref="dialog" class="sheet jp-dialog" aria-labelledby="jpset-title" @dragover="swallow" @drop="swallow" @keydown.esc="back">
    <template v-if="deleting">
      <h2 id="jpset-title">{{ t('avatar.mic.deleteTitle') }}</h2>
      <p>{{ t('avatar.mic.deleteText', { name: editing?.name }) }}</p>
      <div class="buttons sheet-actions">
        <Button ref="keep" :label="t('avatar.mic.cancel')" severity="secondary" text @click="deleting = false" />
        <Button :label="t('avatar.delete')" severity="danger" @click="remove" />
      </div>
    </template>
    <form v-else @submit.prevent="save">
      <h2 id="jpset-title">{{ t(editing ? 'avatar.mic.editTitle' : 'avatar.addSet') }}</h2>
      <div class="field">
        <label for="jpset-name">{{ t('avatar.name') }}</label>
        <InputText id="jpset-name" v-model="name" :maxlength="limits.micAvatar.nameMax" />
      </div>
      <div v-for="slot in SLOTS" :key="slot" class="slot" :class="{ over: over === slot }" @dragover="drag($event, slot)" @dragleave="leave" @drop="drop($event, slot)">
        <span class="thumb" :class="{ blank: !img[slot] }" :style="{ background: img[slot] }" :title="t('avatar.mic.drag')" @click.self="pick(slot)">
          <template v-if="!img[slot]">+</template>
          <button v-else-if="slot !== 'idle'" type="button" :title="t('avatar.mic.remove')" :aria-label="t('avatar.mic.removeLabel', { slot: slotName(slot) })" @click="delete img[slot]">✕</button>
        </span>
        <span>{{ slotName(slot) }}</span>
        <Button
          :data-slot="slot"
          :label="t(img[slot] ? 'avatar.mic.change' : 'avatar.mic.choose')"
          severity="secondary"
          size="small"
          :aria-label="t(img[slot] ? 'avatar.mic.changeLabel' : 'avatar.mic.chooseLabel', { slot: t(`avatar.mic.slot.${slot}`) })"
          @click="pick(slot)"
        />
      </div>
      <input ref="file" type="file" :accept="TYPES.join(',')" hidden @change="picked" />
      <p v-if="error" class="error" role="alert">{{ error }}</p>
      <p class="help">{{ t('avatar.mic.fallback') }}<br />{{ t('avatar.mic.formats', { mb: mb(limits.micAvatar.imageMaxBytes) }) }}</p>
      <p v-if="locked" id="jpset-why" class="help">{{ t('avatar.mic.inUseWhy') }}</p>
      <div class="buttons sheet-actions">
        <Button
          v-if="editing"
          :label="t('avatar.delete')"
          icon="pi pi-trash"
          severity="danger"
          text
          class="delete"
          :disabled="locked"
          :aria-describedby="locked ? 'jpset-why' : undefined"
          @click="deleting = true"
        />
        <Button :label="t('avatar.mic.cancel')" severity="secondary" text @click="dialog?.close()" />
        <Button type="submit" :label="t('avatar.save')" :disabled="!img.idle" />
      </div>
    </form>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { successToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'
import { mb } from '../../../src/errorLimits'
import { type MicSet, SLOTS, type Slot, active, sets } from './sets'

const TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']

const emit = defineEmits<{ removed: [] }>()
const { t } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const file = ref<HTMLInputElement>()
const editing = ref<MicSet>()
const name = ref('')
const img = ref<MicSet['img']>({})
const error = ref('')
const over = ref<Slot>()
const deleting = ref(false)
const keep = ref<{ $el: HTMLElement }>()
// The confirmation opens on 取消, and Esc goes back to the form.
watch(keep, (button) => button?.$el.focus())
function back(e: KeyboardEvent) {
  if (!deleting.value) return
  e.preventDefault()
  deleting.value = false
}
let target: Slot = 'idle'

// The set in use is deleted only when it is the last one.
const locked = computed(() => !!editing.value && editing.value.id === active.value && sets.length > 1)
const slotName = (slot: Slot) => (slot === 'idle' ? t('avatar.mic.required') : t(`avatar.mic.slot.${slot}`))

function open(set?: MicSet) {
  editing.value = set
  name.value = set?.name ?? ''
  img.value = { ...set?.img }
  error.value = ''
  deleting.value = false
  dialog.value?.open()
}
defineExpose({ open })

// A data: URL, since the page's CSP allows no blob: images.
function take(picture: File | undefined, slot: Slot) {
  if (!picture) return
  error.value = !TYPES.includes(picture.type) ? t('avatar.mic.badType') : picture.size > limits.micAvatar.imageMaxBytes ? t('avatar.mic.tooBig', { mb: mb(limits.micAvatar.imageMaxBytes) }) : ''
  if (error.value) return
  const reader = new FileReader()
  reader.onload = () => (img.value[slot] = `url(${reader.result as string}) center / contain no-repeat`)
  reader.readAsDataURL(picture)
}
function pick(slot: Slot) {
  target = slot
  file.value?.click()
}
function picked() {
  take(file.value?.files?.[0], target)
  if (file.value) file.value.value = ''
}
const hasFiles = (e: DragEvent) => !!e.dataTransfer?.types.includes('Files')
/** A file that misses a slot must not make the browser open it; dragged text still drops into the name. */
function swallow(e: DragEvent) {
  if (hasFiles(e)) e.preventDefault()
}
function drag(e: DragEvent, slot: Slot) {
  if (!hasFiles(e)) return
  e.preventDefault()
  over.value = slot
}
function leave(e: DragEvent) {
  if (!(e.currentTarget as Element).contains(e.relatedTarget as Node | null)) over.value = undefined
}
function drop(e: DragEvent, slot: Slot) {
  if (!hasFiles(e)) return
  e.preventDefault()
  over.value = undefined
  take(e.dataTransfer?.files[0], slot)
}

function save() {
  if (!img.value.idle) return
  const saved = name.value.trim() || t('avatar.mic.unnamed')
  if (editing.value) {
    Object.assign(editing.value, { name: saved, img: img.value })
    toast.add(successToast(t('avatar.mic.saved', { name: saved })))
  } else {
    const id = Math.max(0, ...sets.map((s) => s.id)) + 1
    if (!sets.length) active.value = id
    sets.push({ id, name: saved, img: img.value })
    toast.add(successToast(t('avatar.mic.added', { name: saved })))
  }
  dialog.value?.close()
}

function remove() {
  const gone = editing.value!
  sets.splice(sets.indexOf(gone), 1)
  dialog.value?.close()
  toast.add(successToast(t('avatar.mic.deleted', { name: gone.name })))
  emit('removed')
}
</script>

<style scoped>
.jp-dialog {
  width: min(28rem, calc(100vw - 2rem));
}

.field {
  display: grid;
  gap: 0.25rem;
  margin-bottom: 0.75rem;
}

.slot {
  display: grid;
  grid-template-columns: auto 1fr auto;
  align-items: center;
  gap: 0.75rem;
  padding: 0.375rem;
  border: 1px dashed transparent;
  border-radius: 6px;
}

.slot.over {
  border-color: var(--p-primary-color);
}

.thumb {
  position: relative;
  display: grid;
  place-items: center;
  width: 3.5rem;
  height: 3.5rem;
  border-radius: 6px;
  cursor: pointer;
}

.thumb.blank {
  background: var(--p-surface-800);
  color: var(--p-text-muted-color);
}

.thumb button {
  position: absolute;
  top: -0.25rem;
  right: -0.25rem;
  width: 1.5rem;
  height: 1.5rem;
  min-height: 0;
  padding: 0;
  border: 1px solid var(--p-content-border-color);
  border-radius: 999px;
  background: var(--p-content-background);
  color: inherit;
  cursor: pointer;
}

.error {
  color: var(--p-red-400);
}

.help {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
}

.delete {
  margin-inline-end: auto;
}
</style>
