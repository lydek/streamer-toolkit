<template>
  <!-- 跳跳 › 新增／編輯組合, and its delete confirmation. -->
  <AppDialog ref="dialog" class="sheet jp-dialog" aria-labelledby="jpset-title" v-bind="swallowing">
    <template v-if="deleting">
      <h2 id="jpset-title">{{ t('avatar.mic.deleteTitle') }}</h2>
      <p>{{ t('avatar.mic.deleteText', { name: editing?.name }) }}</p>
      <p v-if="error" class="error" role="alert">{{ error }}</p>
      <div class="buttons sheet-actions">
        <Button ref="keep" :label="t('avatar.mic.cancel')" severity="secondary" text @click="deleting = false" />
        <Button :label="t('avatar.delete')" severity="danger" :disabled="busy" @click="remove" />
      </div>
    </template>
    <form v-else @submit.prevent="save">
      <h2 id="jpset-title">{{ t(editing ? 'avatar.mic.editTitle' : 'avatar.addSet') }}</h2>
      <div class="field">
        <label for="jpset-name">{{ t('avatar.name') }}</label>
        <InputText id="jpset-name" v-model="name" :maxlength="limits.micAvatar.nameMax" />
      </div>
      <div v-for="slot in SLOTS" :key="slot" class="slot" :class="{ over: over === slot }" @dragover="drag($event, slot)" @dragleave="leave" @drop="drop($event, slot)">
        <span class="thumb" :class="{ blank: !img[slot] }" :style="img[slot] && { background: look(img[slot].url) }" :title="t('avatar.mic.drag')" @click.self="pick(slot)">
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
      <input ref="file" type="file" :accept="IMAGE_ACCEPT" hidden @change="picked" />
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
          @click="confirmDelete"
        />
        <Button :label="t('avatar.mic.cancel')" severity="secondary" text @click="dialog?.close()" />
        <Button type="submit" :label="t('avatar.save')" :disabled="!img.idle || busy" />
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
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import AppDialog from './AppDialog.vue'
import { IMAGE_ACCEPT } from './cardStyle'
import { errorToast, successToast } from './toasts'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

type MicSet = Schemas['MicSet']
const SLOTS = ['idle', 'talk', 'afk'] as const
type Slot = (typeof SLOTS)[number]
/** What a slot shows: a stored picture (`stored` is its name) or one just chosen (`file` is sent on save). */
interface Picture {
  url: string
  stored?: string
  file?: File
}

const TYPES = ['image/png', 'image/jpeg', 'image/gif', 'image/webp']

const props = defineProps<{
  /** The ID of the set in use. */
  active?: string | null
  /** How many sets there are. */
  total: number
}>()
const emit = defineEmits<{ changed: []; removed: [] }>()
const { t } = useI18n()
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const file = ref<HTMLInputElement>()
const editing = ref<MicSet>()
const name = ref('')
const img = ref<Partial<Record<Slot, Picture>>>({})
const error = ref('')
const over = ref<Slot>()
const deleting = ref(false)
const busy = ref(false)
const keep = ref<{ $el: HTMLElement }>()
let target: Slot = 'idle'
// Bumped on every open, so a save still uploading never touches the dialog opened after it.
let opening = 0

// The confirmation opens on 取消, and Esc goes back to the form.
watch(keep, (button) => button?.$el.focus())
function back(e: KeyboardEvent) {
  if (e.key !== 'Escape' || !deleting.value) return
  e.preventDefault()
  deleting.value = false
}
const hasFiles = (e: DragEvent) => !!e.dataTransfer?.types.includes('Files')
/** A file that misses a slot must not make the browser open it; dragged text still drops into the name. */
function swallow(e: DragEvent) {
  if (hasFiles(e)) e.preventDefault()
}
// Bound as an object: the dialog's own props do not list these DOM events.
const swallowing = { onDragover: swallow, onDrop: swallow, onKeydown: back }

// The set in use is deleted only when it is the last one.
const locked = computed(() => !!editing.value && editing.value.id === props.active && props.total > 1)
const slotName = (slot: Slot) => (slot === 'idle' ? t('avatar.mic.required') : t(`avatar.mic.slot.${slot}`))
const look = (url: string) => `url("${url}") center / contain no-repeat`
const reason = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

function open(set?: MicSet) {
  opening++
  editing.value = set
  name.value = set?.name ?? ''
  img.value = {}
  for (const slot of SLOTS) {
    const p = set?.[slot]
    if (p) img.value[slot] = { url: p.url, stored: p.name }
  }
  error.value = ''
  deleting.value = false
  busy.value = false
  dialog.value?.open()
}
defineExpose({ open })

// A data: URL, since the page's CSP allows no blob: images.
function take(picture: File | undefined, slot: Slot) {
  if (!picture) return
  error.value = !TYPES.includes(picture.type) ? t('avatar.mic.badType') : picture.size > limits.micAvatar.imageMaxBytes ? t('avatar.mic.tooBig', { mb: mb(limits.micAvatar.imageMaxBytes) }) : ''
  if (error.value) return
  const reader = new FileReader()
  reader.onload = () => (img.value[slot] = { url: reader.result as string, file: picture })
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

/** The stored name of a slot's picture; a chosen file is sent first (the Host checks its extension and content). */
async function stored(p: Picture | undefined) {
  if (!p) return null
  if (!p.file) return p.stored!
  const sent = await api(
    client.POST('/api/admin/mic-avatar/pictures', {
      params: { query: { name: p.file.name } },
      // The body is the file itself, not JSON.
      body: p.file as unknown as string,
      bodySerializer: (b: unknown) => b as BodyInit,
      headers: { 'Content-Type': 'application/octet-stream' },
    }),
  )
  return sent.name
}

async function save() {
  if (!img.value.idle || busy.value) return
  busy.value = true
  error.value = ''
  const saved = name.value.trim() || t('avatar.mic.unnamed')
  // Taken before the first upload: the dialog can be closed and opened on another set meanwhile.
  const mine = opening
  const set = editing.value
  const pictures = { ...img.value }
  try {
    const body = { name: saved, idle: (await stored(pictures.idle))!, talk: await stored(pictures.talk), afk: await stored(pictures.afk) }
    if (set) await api(client.PUT('/api/admin/mic-avatar/sets/{id}', { params: { path: { id: set.id } }, body }))
    else await api(client.POST('/api/admin/mic-avatar/sets', { body }))
    toast.add(successToast(t(set ? 'avatar.mic.saved' : 'avatar.mic.added', { name: saved })))
    if (mine === opening) dialog.value?.close()
    emit('changed')
  } catch (e) {
    if (mine === opening && dialog.value?.isOpen) error.value = reason(e)
    else toast.add(errorToast(reason(e)))
  } finally {
    if (mine === opening) busy.value = false
  }
}

function confirmDelete() {
  error.value = ''
  deleting.value = true
}

async function remove() {
  const gone = editing.value!
  // As in save(): the dialog may be opened on another set before the answer comes.
  const mine = opening
  busy.value = true
  error.value = ''
  try {
    await api(client.DELETE('/api/admin/mic-avatar/sets/{id}', { params: { path: { id: gone.id } } }))
    toast.add(successToast(t('avatar.mic.deleted', { name: gone.name })))
    emit('changed')
    if (mine !== opening) return
    dialog.value?.close()
    emit('removed')
  } catch (e) {
    if (mine === opening && dialog.value?.isOpen) error.value = reason(e)
    else toast.add(errorToast(reason(e)))
  } finally {
    if (mine === opening) busy.value = false
  }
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
  background-color: var(--p-surface-800);
  cursor: pointer;
}

.thumb.blank {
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

/* On a touch screen a press reaches past the small ×, up and to the right, so most of the picture still opens the
   file chooser. */
@media (pointer: coarse) {
  .thumb button::after {
    content: '';
    position: absolute;
    inset: -0.9375rem -1.0625rem -0.4375rem -0.3125rem;
  }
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
