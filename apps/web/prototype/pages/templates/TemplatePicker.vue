<template>
  <section class="preview-section" aria-labelledby="preview-heading">
    <div ref="headEl" class="head" :class="{ pin: pinned }">
      <h2 id="preview-heading">{{ t('preview.heading') }}</h2>
      <!-- Search and pager together, so turning the page never moves what is under the heading. -->
      <div class="tools">
        <InputText v-if="searchable" :model-value="query" class="search" type="search" :placeholder="t('tpl.search')" :aria-label="t('tpl.search')" @update:model-value="query = $event ?? ''" />
        <TablePager :page="current" :size="size" :total="matches.length" :sizes="LIST_PAGE_SIZES" @page="(n: number) => (page = n)" @size="resize" />
      </div>
      <Button :label="t('tpl.new')" icon="pi pi-plus" severity="secondary" @click="openNew" />
      <Button :label="t('tpl.import')" icon="pi pi-upload" severity="secondary" @click="openImport" />
    </div>
    <LoadFailed v-if="loadFailed" :message="t('preview.loadFailed')" @retry="refresh" />
    <p v-if="templateError" role="alert">{{ errorMessage(templateError) }}</p>
    <div class="picker" :class="overlay">
      <!-- One template per row; the one preview shows the template in use, or the one asked for with the eye. -->
      <div class="list">
        <div ref="list" class="options" :style="matches.length > size ? { minHeight: `calc(${size} * 3rem - 0.25rem)` } : undefined" role="radiogroup" aria-labelledby="preview-heading">
          <div v-for="key in rows" :key="key" class="row" :class="{ viewing: viewing === key }">
            <label :id="`${domId(key)}-name`" class="choice" :title="library.entries[key]!.fresh ? t('tpl.brokenFresh') : undefined" @click="peek = selected === key ? '' : key">
              <input
                :id="`${domId(key)}-pick`"
                type="radio"
                :name="`${overlay}-template`"
                :value="key"
                :checked="selected === key"
                :disabled="library.entries[key]!.fresh"
                :aria-labelledby="`${domId(key)}-name`"
                @change="pick(key)"
              />
              <span class="name" :title="nameFor(key)">{{ nameFor(key) }}</span>
              <span class="tag">{{ t(library.entries[key]!.builtin ? 'tpl.builtin' : 'tpl.mine') }}</span>
              <span v-if="whyNotNow(key)" class="tag bad" :title="library.entries[key]!.fresh ? undefined : t('tpl.brokenOnAir')">{{ t(`templateEditor.status.${whyNotNow(key)}`) }}</span>
              <span v-else-if="library.drafts[key]?.dirty" class="tag">{{ t('templateEditor.status.dirty') }}</span>
              <span v-if="selected === key" class="applied">{{ t('preview.applied') }}</span>
            </label>
            <div class="acts">
              <Button icon="pi pi-eye" text severity="secondary" :aria-label="t('preview.show', { name: nameFor(key) })" :aria-pressed="viewing === key" @click="peek = key" />
              <Button class="edit" :data-edit="key" :label="t('tpl.edit')" icon="pi pi-pencil" text @click="edit(key)" />
              <Button icon="pi pi-copy" text severity="secondary" :aria-label="t('tpl.copy', { name: nameFor(key) })" @click="copy(key)" />
              <Button icon="pi pi-link" text severity="secondary" :aria-label="t('tpl.url', { name: nameFor(key) })" @click="toast.add(urlToast(nameFor(key), !!library.entries[key]!.fresh))" />
              <Button icon="pi pi-download" text severity="secondary" :aria-label="t('tpl.export', { name: nameFor(key) })" @click="toast.add(successToast(t('tpl.exported', { name: nameFor(key) })))" />
              <!-- A built-in one keeps the room, so the buttons of every row line up. -->
              <Button class="del" :class="{ gone: library.entries[key]!.builtin }" icon="pi pi-trash" text severity="secondary" :aria-label="t('tpl.delete', { name: nameFor(key) })" @click="askDelete(key)" />
            </div>
          </div>
        </div>
        <p v-if="!matches.length" role="status">{{ t('tpl.noMatch') }}</p>
      </div>
      <!-- Templates never render in the admin window. What the Host has is the app's own preview: the overlay in a
           sandbox with scripts only (origin `null`), fed by postMessage. The streamer's own templates and the
           check-in card's exist in the prototype only and draw in TemplateCanvas, sandboxed the same way. Clicking a
           preview picks it (the iframe ignores the pointer), even with its row on another page. A new run replays the
           entrance animation. -->
      <div v-if="viewing" class="box">
        <div class="frame" :class="overlay" @click="viewing !== selected && !library.entries[viewing]!.fresh && pick(viewing)">
          <iframe
            v-if="isOverlay(viewing)"
            :key="`${viewing}:${runs[viewing] ?? 0}`"
            ref="frame"
            class="preview"
            :class="{ silent }"
            sandbox="allow-scripts"
            loading="lazy"
            tabindex="-1"
            :src="`/overlay/${overlay}/?preview&template=${viewing.split(':')[1]}`"
            :title="nameFor(viewing)"
            @load="post(start!())"
          ></iframe>
          <TemplateCanvas v-if="look && (!isOverlay(viewing) || silent)" :key="viewing" :state="look" :title="nameFor(viewing)" :replay="runs[viewing]" />
          <p v-if="!look" class="none">{{ t('tpl.brokenFresh') }}</p>
        </div>
        <PreviewReplay v-if="look" @click="runs[viewing] = (runs[viewing] ?? 0) + 1" />
      </div>
    </div>

    <AppDialog ref="newEl" class="sheet tpl-dialog" aria-labelledby="tpl-new-title">
      <form class="stack" @submit.prevent="create">
        <h2 id="tpl-new-title">{{ t('tpl.new') }}</h2>
        <label for="tpl-new-name">{{ t('tpl.name') }}</label>
        <InputText id="tpl-new-name" v-model="newName" maxlength="40" autocomplete="off" autofocus :placeholder="t('tpl.newName')" />
        <fieldset>
          <legend>{{ t('tpl.base') }}</legend>
          <label v-for="key in keys.filter((k) => library.entries[k]!.builtin)" :key="key" class="base">
            <input v-model="base" type="radio" name="tpl-base" :value="key" />{{ nameFor(key) }}
          </label>
          <label class="base"><input v-model="base" type="radio" name="tpl-base" value="" />{{ t('tpl.blank') }}</label>
        </fieldset>
        <div class="sheet-actions">
          <Button :label="t('tpl.cancel')" text @click="newEl?.close()" />
          <Button type="submit" :label="t('tpl.create')" />
        </div>
      </form>
    </AppDialog>

    <AppDialog ref="importEl" class="sheet tpl-dialog" aria-labelledby="tpl-import-title">
      <div class="stack">
        <h2 id="tpl-import-title">{{ t('tpl.importTitle') }}</h2>
        <p class="hint">{{ t('tpl.importNote') }}</p>
        <Button class="pick" :label="t('tpl.pick')" icon="pi pi-folder-open" severity="secondary" @click="picks++" />
        <p v-if="picks % 2 === 1">
          <i class="pi pi-file" aria-hidden="true"></i> <b>{{ importName }}.zip</b> · {{ t('tpl.importFiles') }}
          <span class="tag ok">{{ t('tpl.importOk') }}</span>
        </p>
        <div v-else-if="picks" class="banner error" role="alert">
          <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
          <span><b>{{ t('tpl.importBadName') }}</b> {{ t('tpl.importBad') }}<br /><code>template.html</code> {{ t('tpl.importBadLine') }}</span>
        </div>
        <div class="sheet-actions">
          <Button :label="t('tpl.cancel')" text autofocus @click="importEl?.close()" />
          <Button :label="t('tpl.import')" :disabled="picks % 2 !== 1" @click="doImport" />
        </div>
      </div>
    </AppDialog>

    <AppDialog ref="deleteEl" class="sheet tpl-dialog" aria-labelledby="tpl-delete-title">
      <div class="stack">
        <h2 id="tpl-delete-title">{{ t('tpl.deleteTitle', { name: deleting ? nameFor(deleting) : '' }) }}</h2>
        <p>{{ t('tpl.deleteScenes') }}</p>
        <ul>
          <li>{{ t('tpl.sceneChat') }}</li>
          <li>{{ t('tpl.sceneSong') }}</li>
        </ul>
        <p v-if="alertKindsOf(deleting).length">{{ t('tpl.deleteKinds', { kinds: formatList(alertKindsOf(deleting).map((kind) => t(`alerts.kinds.${kind}`))) }) }}</p>
        <p class="hint"><i class="pi pi-exclamation-triangle" aria-hidden="true"></i> {{ t('tpl.obsOff') }}</p>
        <div class="sheet-actions">
          <Button :label="t('tpl.cancel')" text autofocus @click="deleteEl?.close()" />
          <Button :label="t('tpl.deleteConfirm')" severity="danger" @click="confirmDelete" />
        </div>
      </div>
    </AppDialog>
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { WS_RETRY_MS } from '../../../src/overlay/socket'
import { useRouter } from 'vue-router'
import { errorMessage } from '../../../src/i18n'
import type { PreviewBadges } from '../../../src/overlay/chat/badges'
import type { Incoming } from '../../../src/overlay/chat/chat'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { LIST_PAGE_SIZES } from '../../../src/admin/tableSort'
import TablePager from '../../../src/admin/TablePager.vue'
import { useBarPin } from '../../../src/admin/stickyBar'
import PreviewReplay from '../../../src/admin/PreviewReplay.vue'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { latestOnly } from '../../../src/admin/latest'
import { useLiveEvents } from '../../../src/admin/liveState'
import { OVERLAY_READS } from '../../../src/admin/overlayReads'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import TemplateCanvas from '../template-editor/TemplateCanvas.vue'
import { formatList } from '../../../src/format'
import { IMPORTED, whyNot } from '../template-editor/model'
import { add, alertKindsOf, blank, clone, copyOf, duplicate, keysOf, library, nameOfTemplate, newKey, remove, shownOf, urlToast } from '../template-editor/store'

// The template library of an overlay's full page: one row per template and one live preview.
const props = defineProps<{
  overlay: 'chat' | 'alerts' | 'checkin'
  /** The built-in templates the Host has; none for the check-in card, whose templates exist in the prototype only. */
  ids?: string[]
  label?: (id: string) => string
  /** What an overlay preview starts from, posted when it loads, after each new snapshot and on `repost`. */
  start?: () => (Incoming | PreviewBadges)[]
  /** Sees each live event before it is forwarded to the previews. */
  onLive?: (msg: Incoming) => void
}>()

const { t } = useI18n()
// The heading with its search and pager stays under the app bar while the templates scroll, so a template can be searched or the
// page turned from anywhere in the list.
const headEl = ref<HTMLElement>()
const pinned = useBarPin(headEl)
const toast = useToast()
const router = useRouter()
const list = ref<HTMLElement>()
// How often each preview was replayed.
const runs = reactive<Record<string, number>>({})
const templateError = ref<string | null>(null)
const loadFailed = ref(false)

const keys = computed(() => keysOf(props.overlay))
const selected = computed(() => library.defaults[props.overlay])
const domId = (key: string) => key.replace(':', '-')
const isOverlay = (key: string) => !!library.entries[key]?.builtin && !!props.ids?.includes(key.split(':')[1]!)
const nameFor = (key: string) => (isOverlay(key) ? props.label!(key.split(':')[1]!) : nameOfTemplate(key))
const SAMPLE = { chat: '3', alerts: 'subscribe', checkin: 'new' }
// The template asked for with the eye; otherwise the preview follows the one in use.
const peek = ref('')
const viewing = computed(() => [peek.value, selected.value].find((k) => keys.value.includes(k)) ?? keys.value[0] ?? '')
const look = computed(() => {
  const shown = viewing.value ? shownOf(viewing.value) : undefined
  return shown && { ...shown, sample: SAMPLE[props.overlay], stampAt: undefined }
})

// One page of rows, so the list is as tall however many there are. A search box once long.
const page = ref(0)
const size = ref(LIST_PAGE_SIZES[0]!)
function resize(n: number) {
  size.value = n
  page.value = 0
}
const query = ref('')
watch(query, () => (page.value = 0))
const searchable = computed(() => keys.value.length > 15)
const matches = computed(() => {
  const q = searchable.value ? query.value.trim().toLowerCase() : ''
  return q ? keys.value.filter((k) => nameFor(k).toLowerCase().includes(q)) : keys.value
})
// Deleting the last row of the last page leaves the page before it.
const current = computed(() => Math.min(page.value, Math.max(0, Math.ceil(matches.value.length / size.value) - 1)))
const rows = computed(() => matches.value.slice(current.value * size.value, (current.value + 1) * size.value))
/** A new template shows at once, wherever it landed in the list; resolves once its row is drawn. */
async function reveal(key: string) {
  query.value = ''
  peek.value = key
  // After the query's watcher has gone back to the first page.
  await nextTick()
  page.value = Math.floor(Math.max(0, keys.value.indexOf(key)) / size.value)
  await nextTick()
}

/** Why its draft cannot be applied now, if so. */
const whyNotNow = (key: string) => whyNot(library.drafts[key] ?? library.entries[key]!)

let choosing = false
let next: string | undefined

const frame = ref<HTMLIFrameElement>()

// Some browsers load nothing in the overlay's sandboxed frame. One that has not said it runs (overlay/ready.ts) after a
// while gives way to the template as the editor draws it, until it does.
const READY_MS = 2000
const loaded = ref(false)
const late = ref(false)
const silent = computed(() => late.value && !loaded.value)
const heard = (e: MessageEvent) => {
  if (e.source === frame.value?.contentWindow && e.data?.type === 'overlay:ready') loaded.value = true
}
let wait: ReturnType<typeof setTimeout> | undefined
onMounted(() => {
  addEventListener('message', heard)
  wait = setTimeout(() => (late.value = true), READY_MS)
})
onBeforeUnmount(() => {
  removeEventListener('message', heard)
  clearTimeout(wait)
})
// The iframes' origin is `null`, which no targetOrigin can name; what goes in is public overlay data only.
const post = (msgs: (Incoming | PreviewBadges)[]) => msgs.forEach((m) => frame.value?.contentWindow?.postMessage(m, '*'))
defineExpose({ repost: () => post(props.start?.() ?? []) })

useLiveEvents(WS_RETRY_MS, (msg) => {
  props.onLive?.(msg)
  // Rebuilt rather than forwarded, so an empty overlay still shows its samples.
  if (msg.type === 'snapshot') post(props.start?.() ?? [])
  else if (OVERLAY_READS[props.overlay].includes(msg.type)) post([msg])
  if (msg.type === 'template.changed' && msg.payload.overlay === props.overlay) void refresh()
})

type Status = { selected: string; error?: string | null }
const read = (): Promise<Status> =>
  props.overlay === 'chat'
    ? api(client.GET('/api/admin/templates/chat'))
    : api(client.GET('/api/admin/templates/alerts'))

const save = (id: string) =>
  props.overlay === 'chat'
    ? api(client.PUT('/api/admin/templates/chat', { body: { selected: id as Schemas['ChatTemplate'] } }))
    : api(client.PUT('/api/admin/templates/alerts', { body: { selected: id as Schemas['AlertTemplate'] } }))

/** The selected template, and (chat only) why the user template is not in use: the overlay shows the default. */
const latest = latestOnly(
  read,
  (status) => {
    // A switch still in flight wins over an older answer, and reads again once it is over.
    if (choosing) return
    // One of the streamer's own is not the Host's to say.
    if (library.entries[selected.value]?.builtin) library.defaults[props.overlay] = `${props.overlay}:${status.selected}`
    templateError.value = status.error ?? null
    loadFailed.value = false
  },
  // Say so instead of showing no template picked; the next template change tries again.
  () => void (loadFailed.value = true),
)
const refresh = async () => (props.overlay === 'checkin' ? undefined : latest())

/** Saves one pick at a time and then only the latest, so quick arrow-key moves cannot land out of order. */
async function choose(id: string) {
  next = id
  if (choosing) return
  choosing = true
  try {
    while (next) {
      const pick = next
      next = undefined
      try {
        await save(pick)
      } catch (e) {
        toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
      }
    }
  } finally {
    choosing = false
  }
  // Shows what the Host really has: the old template after a failure.
  await refresh()
}

function pick(key: string) {
  library.defaults[props.overlay] = key
  peek.value = ''
  if (isOverlay(key)) void choose(key.split(':')[1]!)
}

const edit = (key: string) => void router.push({ path: '/template-editor', query: { t: key } })

async function copy(key: string) {
  const name = copyOf(props.overlay, nameFor(key))
  const made = duplicate(key, name)
  toast.add(successToast(t('tpl.copied', { name })))
  await reveal(made)
  list.value?.querySelector<HTMLElement>(`[data-edit="${made}"]`)?.focus()
}

const newEl = ref<InstanceType<typeof AppDialog>>()
const newName = ref('')
const base = ref('')
function openNew() {
  newName.value = ''
  base.value = keys.value.find((k) => library.entries[k]!.builtin) ?? ''
  newEl.value?.open()
}
function create() {
  newEl.value?.close()
  const name = newName.value.trim() || t('tpl.newName')
  edit(base.value ? duplicate(base.value, name) : blank(props.overlay, name))
}

const importEl = ref<InstanceType<typeof AppDialog>>()
// Importing is faked as in the old file: the first pick passes the checks, the next shows a rejected file.
const picks = ref(0)
const importName = computed(() => t(`tpl.sample.${props.overlay}`))
function openImport() {
  picks.value = 0
  importEl.value?.open()
}
function doImport() {
  importEl.value?.close()
  const made = newKey(props.overlay)
  add(made, { ...clone(IMPORTED[props.overlay]), name: importName.value }, keys.value[keys.value.length - 1]!)
  void reveal(made)
  toast.add(successToast(t('tpl.imported', { name: importName.value })))
}

const deleteEl = ref<InstanceType<typeof AppDialog>>()
const deleting = ref('')
function askDelete(key: string) {
  if (selected.value === key) {
    toast.add({ severity: 'info', summary: t('tpl.isDefault', { name: nameFor(key) }), life: 4000 })
    return
  }
  deleting.value = key
  deleteEl.value?.open()
}
function confirmDelete() {
  const name = nameFor(deleting.value)
  deleteEl.value?.close()
  remove(deleting.value)
  deleting.value = ''
  toast.add(successToast(t('tpl.deleted', { name })))
}

onMounted(refresh)
</script>

<style scoped>
.preview-section {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
}

.head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
}

@container view (min-width: 45rem) {
  .head.pin {
    position: sticky;
    top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px));
    z-index: 4;
    padding-block: 0.5rem;
    background: var(--p-surface-950);
  }
}

.preview-section h2 {
  margin: 0;
}

.hint {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.search {
  width: 16rem;
  max-width: 100%;
  flex: 0 1 16rem;
}

.tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 0.5rem 0.75rem;
  min-width: 0;
  margin-left: auto;
}

.picker {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 18rem;
  gap: 1rem;
  align-items: start;
}

.picker.chat {
  grid-template-columns: minmax(0, 1fr) 14rem;
}

.list {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
  justify-items: start;
  min-width: 0;
}

.list p {
  margin: 0.5rem 0;
}

.options {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 0.25rem;
  width: 100%;
}

/* The one button that removes something keeps its distance from the ones beside it. */
.acts .del {
  margin-inline-start: 0.75rem;
}

.acts .gone {
  visibility: hidden;
}

.row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  padding: 0 0.25rem 0 0;
  border: 2px solid transparent;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.row:hover,
.row.viewing {
  background: var(--p-surface-800);
}

.row:has(input:checked) {
  border-color: var(--p-primary-color);
}

.row:has(input:focus-visible) {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 2px;
}

.acts {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  margin-left: auto;
}

.acts .edit {
  white-space: nowrap;
}

.choice {
  display: flex;
  flex: 1 1 12rem;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.5rem;
  min-width: 0;
  padding: 0.5rem 0.625rem;
  font-weight: 600;
  cursor: pointer;
}

/* One line, the name cut short: every row is as tall as the next, so the list under it does not move as the pages are turned. */
.choice {
  flex-wrap: nowrap;
}

.name {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.choice > :not(.name) {
  flex: none;
}

/* No room beside the list: the preview goes above it. */
@media (max-width: 800px) {
  .picker,
  .picker.chat {
    grid-template-columns: minmax(0, 1fr);
  }

  .box {
    order: -1;
    width: 100%;
    max-width: 24rem;
  }

  .picker.chat .box {
    max-width: 14rem;
  }
}

.tag {
  padding: 0 0.375rem;
  border-radius: 4px;
  background: var(--p-surface-700);
  font-size: 0.75rem;
  font-weight: 400;
}

.tag.bad {
  color: var(--p-red-400);
}

.tag.ok {
  color: var(--p-green-400);
}

/* The preview stays in view while the rows beside it scroll. */
.box {
  position: sticky;
  top: calc(var(--appbar-h, 0px) + var(--page-top-h, 0px) + var(--list-bar-h, 0px) + 0.75rem);
}

@media (max-width: 800px) {
  .box {
    position: relative;
    top: auto;
  }
}

.applied {
  /* On a light theme the primary on the hover fill (surface-800) falls under 4.5:1; one step darker reads. */
  color: light-dark(var(--p-primary-600), var(--p-primary-color));
  font-size: 0.8125rem;
  font-weight: 400;
}

.choice input {
  flex: none;
  width: 1.25rem;
  height: 1.25rem;
  margin: 0;
  accent-color: var(--p-primary-color);
}

/* A disabled control swallows the click: the row still shows its template. */
.choice input:disabled {
  pointer-events: none;
}

/* OBS browser sources are transparent: a dark checkerboard stands in for the scene. Each frame has the ratio of its
   overlay's suggested OBS size: alerts 1920 × 1080, chat 400 × 600. */
.frame {
  position: relative;
  display: block;
  aspect-ratio: 16 / 9;
  overflow: hidden;
  border-radius: 4px;
  background: repeating-conic-gradient(#1b1d2a 0 25%, #222433 0 50%) 0 0 / 1rem 1rem;
  cursor: pointer;
  --scale: 0.35;
}

.preview.silent {
  visibility: hidden;
}

.none {
  position: absolute;
  inset: 0;
  display: grid;
  place-content: center;
  margin: 0;
  padding: 1rem;
  text-align: center;
}

.frame.chat {
  aspect-ratio: 2 / 3;
  container-type: inline-size;
  /* 400px wide inside, as in OBS (tan(atan2()) divides two lengths). */
  --scale: tan(atan2(100cqw, 400px));
}

/* The overlay at its own sizes in a frame `1 / --scale` times bigger, scaled down to fit the card whole.
   Its color scheme matches the overlay's, or the browser paints the frame opaque white behind it. */
.preview {
  position: absolute;
  top: 0;
  left: 0;
  width: calc(100% / var(--scale));
  height: calc(100% / var(--scale));
  border: 0;
  background: transparent;
  /* Light, as the framed page has no color-scheme of its own: a scheme that differs from the page's makes the
     browser paint the frame opaque white, and `normal` here takes the admin's dark one from its meta tag. */
  color-scheme: light;
  transform: scale(var(--scale));
  transform-origin: 0 0;
  pointer-events: none;
}

/* The card is 2:1 and does not fill the 16:9 frame. */
.frame.checkin .template-canvas {
  position: absolute;
  top: 50%;
  left: 14.5%;
  width: 71%;
  height: auto;
  aspect-ratio: 2 / 1;
  border-radius: 0.25rem;
  box-shadow: 0 0 0 1px #ffffff1a;
  transform: translateY(-50%);
}

.tpl-dialog {
  width: min(28rem, 100%);
}

.stack h2 {
  margin: 0;
}

fieldset {
  margin: 0;
  padding: 0;
  border: 0;
}

.base {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.25rem 0;
}

.base input {
  accent-color: var(--p-primary-color);
}

.pick {
  align-self: flex-start;
}

.sheet-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
}
</style>
