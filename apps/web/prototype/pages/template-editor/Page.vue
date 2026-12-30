<template>
  <!-- The shared overlay template editor: click a part, drag it, keep a draft and apply it. -->
  <main>
    <header class="head">
      <Button :label="t('templateEditor.toolbar.back')" icon="pi pi-arrow-left" severity="secondary" @click="router.push(KINDS[st.kind].from)" />
      <span class="badge kind-icon" aria-hidden="true"><i class="pi pi-palette"></i></span>
      <div class="title">
        <h1 class="sr-only">{{ st.name }}</h1>
        <Select :model-value="st.key" :options="keysOf(st.kind).map((value) => ({ value, label: nameOfTemplate(value) }))" option-label="label" option-value="value" :aria-label="t('templateEditor.toolbar.template')" @update:model-value="open" />
        <span class="muted">{{ st.builtin ? t('templateEditor.toolbar.builtinTag', { kind: KINDS[st.kind].name }) : KINDS[st.kind].name }}</span>
      </div>
      <span class="chip" :class="status.look" role="status">{{ status.text }}</span>
      <div class="end">
        <Button icon="pi pi-ellipsis-h" text severity="secondary" :aria-label="t('templateEditor.toolbar.more')" aria-haspopup="true" aria-controls="tpl-more" @click="menu?.toggle($event)" />
        <Menu id="tpl-more" ref="menu" :model="items" popup />
        <Button :label="t('templateEditor.toolbar.apply')" icon="pi pi-check" :disabled="status.bad || !st.dirty" @click="apply" />
      </div>
    </header>

    <p v-if="st.builtin || copiedAs === st.key" class="banner page">
      <i class="pi pi-info-circle" aria-hidden="true"></i>
      <span>{{ st.builtin ? t('templateEditor.banner.builtin', { name: copyOf(st.kind, st.name) }) : t('templateEditor.banner.copied', { name: st.name }) }}</span>
    </p>
    <div v-if="st.errors" class="banner error page" role="alert">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>
        {{ t('templateEditor.banner.broken') }}
        <ul>
          <!-- Sample errors: the Host will send the file, line, column and offending text. -->
          <i18n-t keypath="templateEditor.banner.undeclared" tag="li" scope="global">
            <template #file><code>template.html</code></template>
            <template #line>14</template>
            <template #column>3</template>
            <template #part><code>data-part="glow"</code></template>
            <template #manifest><code>template.json</code></template>
          </i18n-t>
          <i18n-t keypath="templateEditor.banner.forbidden" tag="li" scope="global">
            <template #file><code>template.html</code></template>
            <template #line>20</template>
            <template #column>9</template>
            <template #attribute><code>onclick</code></template>
          </i18n-t>
        </ul>
      </span>
    </div>

    <div class="wrap">
      <div class="te">
        <!-- Stacked, the list is below the preview and the parts: its add buttons lead the page instead. -->
        <div class="adds adds-top" role="group" :aria-label="t('templateEditor.layers.addGroup')">
          <Button :label="t('templateEditor.layers.image')" icon="pi pi-plus" size="small" severity="secondary" :aria-label="t('templateEditor.layers.addImage')" :disabled="st.layers.length >= MAX_LAYERS" @click="newLayer('image')" />
          <Button :label="t('templateEditor.layers.text')" icon="pi pi-plus" size="small" severity="secondary" :aria-label="t('templateEditor.layers.addText')" :disabled="st.layers.length >= MAX_LAYERS" @click="newLayer('text')" />
        </div>
        <section ref="side" class="card side" :aria-label="t('templateEditor.layers.title')">
          <ul class="layers">
            <li class="layer">
              <button type="button" class="pick" :aria-pressed="!st.sel" @click="select(st, null)"><i class="pi pi-sliders-h" aria-hidden="true"></i><span>{{ t('templateEditor.layers.whole') }}</span></button>
            </li>
          </ul>
          <h2 id="tpl-core">{{ t('templateEditor.layers.parts') }}</h2>
          <ul class="layers" aria-labelledby="tpl-core">
            <li v-for="p in KINDS[st.kind].parts" :key="p.id" class="layer" :class="{ off: !shown(p) }">
              <button type="button" class="pick" :aria-pressed="sameSel(st.sel, { t: 'p', id: p.id })" @click="select(st, { t: 'p', id: p.id })"><i :class="['pi', p.icon]" aria-hidden="true"></i><span>{{ p.label }}</span></button>
              <button type="button" class="icon" :aria-pressed="shown(p)" :aria-label="t('templateEditor.layers.show', { name: p.label })" @click="eye(p)"><i :class="['pi', shown(p) ? 'pi-eye' : 'pi-eye-slash']" aria-hidden="true"></i></button>
            </li>
          </ul>
          <!-- The add buttons sit with the heading, so they stay put as the list grows. -->
          <div class="adds">
            <h2 id="tpl-custom">{{ t('templateEditor.layers.title') }}</h2>
            <Button :label="t('templateEditor.layers.image')" icon="pi pi-plus" size="small" severity="secondary" :aria-label="t('templateEditor.layers.addImage')" :disabled="st.layers.length >= MAX_LAYERS" @click="newLayer('image')" />
            <Button :label="t('templateEditor.layers.text')" icon="pi pi-plus" size="small" severity="secondary" :aria-label="t('templateEditor.layers.addText')" :disabled="st.layers.length >= MAX_LAYERS" @click="newLayer('text')" />
          </div>
          <ul v-if="st.layers.length" class="layers" aria-labelledby="tpl-custom">
            <!-- Later in the list is further front, so the list shows them reversed. -->
            <li v-for="{ l, i } in shownLayers" :key="l.id" :data-layer="l.id" class="layer" :class="{ off: !l.visible }">
              <button type="button" class="pick" :aria-pressed="sameSel(st.sel, { t: 'l', id: l.id })" @click="select(st, { t: 'l', id: l.id })"><i :class="['pi', l.type === 'image' ? 'pi-image' : 'pi-pencil']" aria-hidden="true"></i><span :title="layerName(l)">{{ layerName(l) }}</span></button>
              <button type="button" class="icon" :aria-pressed="l.visible" :aria-label="t('templateEditor.layers.show', { name: layerName(l) })" @click="toggleLayer(l)"><i :class="['pi', l.visible ? 'pi-eye' : 'pi-eye-slash']" aria-hidden="true"></i></button>
              <button type="button" class="icon more" :aria-label="t('templateEditor.layers.forward', { name: layerName(l) })" :disabled="i === st.layers.length - 1" data-move="1" @click="order(i, 1)"><i class="pi pi-arrow-up" aria-hidden="true"></i></button>
              <button type="button" class="icon more" :aria-label="t('templateEditor.layers.backward', { name: layerName(l) })" :disabled="i === 0" data-move="-1" @click="order(i, -1)"><i class="pi pi-arrow-down" aria-hidden="true"></i></button>
              <button type="button" class="icon more" :aria-label="t('templateEditor.layers.delete', { name: layerName(l) })" @click="secondPress($event) || deleteLayer(l.id)"><i class="pi pi-trash" aria-hidden="true"></i></button>
            </li>
          </ul>
          <Button v-if="st.layers.length > LAYERS_FIRST" :label="allLayers ? t('shownList.less') : t('shownList.all', { n: st.layers.length })" text size="small" :aria-expanded="allLayers" @click="allLayers = !allLayers" />
        </section>
        <TemplateStage ref="stage" class="stage-col" :state="st" @words="openWords" @tall="st.tall = $event" />
        <TemplatePanel class="panel-col" :state="st" :frame="() => stage?.frame()" @words="openWords" @packs="packsEl?.open()" @help="helpEl?.open()" @replay="stage?.replay($event)" />
      </div>
    </div>

    <AppDialog ref="helpEl" class="sheet tpl-wide" aria-labelledby="tpl-help">
      <h2 id="tpl-help">{{ t('templateEditor.help.title') }}</h2>
      <dl>
        <dt>{{ t('templateEditor.help.files') }}</dt>
        <dd>
          <ul>
            <i18n-t keypath="templateEditor.help.manifest" tag="li" scope="global">
              <template #file><code>template.json</code></template>
              <template #parts><code>parts</code></template>
              <template #vars><code>vars</code></template>
              <template #layers><code>layers</code></template>
            </i18n-t>
            <i18n-t keypath="templateEditor.help.markup" tag="li" scope="global">
              <template #file><code>template.html</code></template>
              <template #field><code>data-field</code></template>
              <template #list><code>data-list</code></template>
              <template #part><code>data-part</code></template>
            </i18n-t>
            <i18n-t keypath="templateEditor.help.styles" tag="li" scope="global">
              <template #style><code>style.css</code></template>
              <template #vars><code>vars.json</code></template>
              <template #layout><code>layout.json</code></template>
              <template #custom><code>custom.css</code></template>
            </i18n-t>
            <i18n-t keypath="templateEditor.help.generated" tag="li" scope="global">
              <template #layoutCss><code>layout.css</code></template>
              <template #layout><code>layout.json</code></template>
            </i18n-t>
            <li>{{ t('templateEditor.help.assets') }}</li>
          </ul>
        </dd>
        <dt>{{ t('templateEditor.help.no') }}</dt>
        <i18n-t keypath="templateEditor.help.noList" tag="dd" scope="global">
          <template #js><code>.js</code></template>
          <template #script><code>&lt;script&gt;</code></template>
          <template #on><code>on*</code></template>
          <template #javascript><code>javascript:</code></template>
          <template #iframe><code>&lt;iframe&gt;</code></template>
          <template #base><code>&lt;base&gt;</code></template>
          <template #meta><code>&lt;meta&gt;</code></template>
          <template #con><code>CON</code></template>
        </i18n-t>
        <dt>{{ t('templateEditor.help.chat') }}</dt>
        <i18n-t keypath="templateEditor.help.chatRoles" tag="dd" scope="global">
          <template #roles><code>data-roles</code></template>
          <template #broadcaster><code>broadcaster</code></template>
          <template #moderator><code>moderator</code></template>
          <template #vip><code>vip</code></template>
          <template #subscriber><code>subscriber</code></template>
          <template #custom><code>role-&lt;id&gt;</code></template>
          <template #first><code>data-first</code></template>
          <template #bits><code>data-bits</code></template>
          <template #highlighted><code>data-highlighted</code></template>
          <template #template><code>&lt;template data-item data-kind="event"&gt;</code></template>
          <template #kind><code>data-kind</code></template>
        </i18n-t>
        <dt>{{ t('templateEditor.help.size') }}</dt>
        <dd>{{ t('templateEditor.help.sizeText', { zip: MAX_ZIP_BYTES / MB, files: MAX_ZIP_FILES, unpacked: MAX_UNPACKED_BYTES / MB }) }}</dd>
        <dt>{{ t('templateEditor.help.how') }}</dt>
        <dd>{{ t('templateEditor.help.howText') }}</dd>
      </dl>
      <div class="sheet-actions"><Button :label="t('templateEditor.help.close')" autofocus @click="helpEl?.close()" /></div>
    </AppDialog>

    <AppDialog ref="histEl" class="sheet tpl-wide" aria-labelledby="tpl-hist">
      <h2 id="tpl-hist">{{ t('templateEditor.history.title') }}</h2>
      <p class="muted">{{ t('templateEditor.history.note', { n: HISTORY_LIMIT }) }}</p>
      <ul class="hist">
        <li v-for="{ h, i } in st.hist.map((h, i) => ({ h, i })).reverse()" :key="i">
          <b>{{ h.at }}</b>
          <span v-if="i === st.hist.length - 1" class="tag">{{ t('templateEditor.history.onAir') }}</span>
          <Button v-if="i !== st.hist.length - 1 || st.dirty" :label="t('templateEditor.history.restore')" text @click="restore(i)" />
        </li>
        <li v-if="!st.hist.length" class="muted">{{ t('templateEditor.history.none') }}</li>
      </ul>
      <div class="sheet-actions"><Button :label="t('templateEditor.help.close')" autofocus @click="histEl?.close()" /></div>
    </AppDialog>

    <AppDialog ref="nameEl" class="sheet tpl-small" aria-labelledby="tpl-name-title">
      <form class="stack" @submit.prevent="named">
        <h2 id="tpl-name-title">{{ naming.title }}</h2>
        <label for="tpl-name">{{ t('templateEditor.nameDialog.label') }}</label>
        <InputText id="tpl-name" v-model="naming.value" maxlength="40" autocomplete="off" autofocus />
        <div class="sheet-actions">
          <Button :label="t('templateEditor.nameDialog.cancel')" text @click="nameEl?.close()" />
          <Button type="submit" :label="t('templateEditor.nameDialog.confirm')" />
        </div>
      </form>
    </AppDialog>

    <PacksDialog ref="packsEl" />

    <AppDialog ref="wordsEl" class="sheet tpl-small" aria-labelledby="tpl-words-title" aria-describedby="tpl-words-note">
      <form class="stack" @submit.prevent="saveWords">
        <h2 id="tpl-words-title">{{ t('templateEditor.wording.title', { name: editing.label }) }}</h2>
        <p id="tpl-words-note" class="muted">{{ t(SHARED[editing.o]) }}</p>
        <label for="tpl-words">{{ t('templateEditor.wording.label') }}</label>
        <VarInput id="tpl-words" v-model="editing.value" :chips="editing.chips" :names="editing.names" :hash="editing.o === 'checkin'" maxlength="100" autofocus :placeholder="editing.def" />
        <div class="sheet-actions">
          <Button class="reset" :label="t('templateEditor.wording.reset')" text @click="editing.value = ''" />
          <Button :label="t('templateEditor.wording.cancel')" text @click="wordsEl?.close()" />
          <Button type="submit" :label="t('templateEditor.wording.save')" />
        </div>
      </form>
    </AppDialog>
  </main>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Menu from 'openvue/menu'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, onMounted, reactive, ref, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRoute, useRouter } from 'vue-router'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { setOpen, useDock } from '../../../src/admin/dock'
import { successToast } from '../../../src/admin/toasts'
import { HISTORY_LIMIT, MAX_LAYERS, addLayer, applied, change, jump, mend, removeLayer, sameSel, select, step } from './editor'
import { KINDS, type Kind, type Layer, type Part, WORDS, fieldLabel, whyNot } from './model'
import { layerName } from './render'
import PacksDialog from './PacksDialog.vue'
import TemplatePanel from './TemplatePanel.vue'
import TemplateStage from './TemplateStage.vue'
import VarInput from '../../../src/admin/VarInput.vue'
import { CARD_FIELDS, cardContent, cardText, copyOf, draftOf, duplicate, keysOf, library, nameOfTemplate, urlToast, wantedKey, words } from './store'
import { secondPress } from '../../../src/admin/page'

const route = useRoute()
const router = useRouter()
const toast = useToast()
const { t } = useI18n()
// The Host's limits for a template zip, which the format help states.
const MB = 1024 * 1024
const MAX_ZIP_BYTES = 10 * MB
const MAX_ZIP_FILES = 200
const MAX_UNPACKED_BYTES = 20 * MB

// `?t=<kind>:<id>`; see wantedKey for one that is not there.
const wanted = () => wantedKey(route.query.t)
const key = ref(wanted())
watch(
  () => route.query.t,
  (t) => {
    if (route.path !== '/template-editor') return
    key.value = wanted()
    // The address says what is open.
    if (t && t !== key.value) void router.replace({ query: { t: key.value } })
  },
  { immediate: true },
)
const st = computed(() => draftOf(key.value))

// The first change copies a built-in template: follow the draft to its new key.
const copiedAs = ref('')
watch(
  () => st.value.key,
  (now) => {
    if (now === key.value || st.value.key !== now) return
    copiedAs.value = now
    key.value = now
    void router.replace({ query: { t: now } })
  },
  { flush: 'sync' },
)
const open = (to: string) => void router.replace({ query: { t: to } })

const stage = useTemplateRef('stage')
const status = computed(() => {
  const s = st.value
  const bad = whyNot(s)
  return {
    bad: !!bad,
    look: bad ? 'bad' : s.dirty ? 'warn' : 'ok',
    text: t(`templateEditor.status.${bad || (s.dirty ? 'dirty' : 'applied')}`),
  }
})

function apply() {
  applied(st.value)
  toast.add(successToast(t('templateEditor.toast.applied', { name: st.value.name })))
}

const shown = (p: Part) => (p.show ? !!st.value.vals[p.show] : !st.value.hide[p.id])
function eye(p: Part) {
  const s = st.value
  if (p.show) s.vals[p.show] = !s.vals[p.show]
  else s.hide[p.id] = !s.hide[p.id]
  change(s)
}
const side = useTemplateRef('side')
// The front layers until asked for all; the selected one always shows.
const LAYERS_FIRST = 10
const allLayers = ref(false)
const shownLayers = computed(() =>
  st.value.layers
    .map((l, i) => ({ l, i }))
    .reverse()
    .filter(({ l }, n) => allLayers.value || n < LAYERS_FIRST || sameSel(st.value.sel, { t: 'l', id: l.id })),
)
async function newLayer(type: Layer['type']) {
  addLayer(st.value, type)
  await nextTick()
  side.value?.querySelector('.pick[aria-pressed="true"]')?.scrollIntoView({ block: 'nearest' })
}
function toggleLayer(l: Layer) {
  l.visible = !l.visible
  change(st.value)
}
// A row's move and delete buttons show only while the row has the focus, so its name takes it first.
function focusInRow(row: Element | null | undefined, ...buttons: string[]) {
  row?.querySelector<HTMLElement>('.pick')?.focus()
  for (const sel of buttons) {
    const button = row?.querySelector<HTMLButtonElement>(sel)
    if (button && !button.disabled) return button.focus()
  }
}
// Moving a row, or reaching an end where its button greys, drops the focus: it stays on that row's move buttons.
async function order(i: number, by: 1 | -1) {
  const list = st.value.layers
  const id = list[i]!.id
  list.splice(i + by, 0, ...list.splice(i, 1))
  change(st.value)
  await nextTick()
  const row = () => side.value?.querySelector(`[data-layer="${id}"]`)
  // Moved past the layers shown at first: all of them show, so it can be moved on.
  if (!row()) {
    allLayers.value = true
    await nextTick()
  }
  focusInRow(row(), `[data-move="${by}"]`, `[data-move="${-by}"]`)
}
// The row goes with its button: the focus takes the name of the row now in its place (its delete button would take that one
// too under the same key), else the whole-layout row.
async function deleteLayer(id: string) {
  const rows = () => [...(side.value?.querySelectorAll('[data-layer]') ?? [])]
  const at = rows().findIndex((r) => r.getAttribute('data-layer') === id)
  removeLayer(st.value, id)
  toast.add(successToast(t('templateEditor.layers.deleted')))
  await nextTick()
  const left = rows()
  if (left.length) focusInRow(left[Math.min(at, left.length - 1)])
  else side.value?.querySelector<HTMLElement>('.pick')?.focus()
}

const helpEl = ref<InstanceType<typeof AppDialog>>()
const histEl = ref<InstanceType<typeof AppDialog>>()
/** Restoring makes that version both the draft and what OBS shows. */
function restore(i: number) {
  const h = st.value.hist[i]!
  histEl.value?.close()
  jump(st.value, h.snap)
  applied(st.value)
  toast.add(successToast(t('templateEditor.history.restored', { at: h.at })))
}

const nameEl = ref<InstanceType<typeof AppDialog>>()
const naming = reactive({ title: '', value: '', done: (() => {}) as (name: string) => void })
function askName(title: string, value: string, done: (name: string) => void) {
  Object.assign(naming, { title, value, done })
  nameEl.value?.open()
}
function named() {
  const name = naming.value.trim()
  nameEl.value?.close()
  if (name) naming.done(name)
}

// ⋯: actions used now and then.
const menu = ref<InstanceType<typeof Menu>>()
const items = computed(() => {
  const s = st.value
  return [
    { label: t('templateEditor.menu.history'), icon: 'pi pi-history', visible: !s.builtin, command: () => histEl.value?.open() },
    {
      label: t('templateEditor.menu.rename'),
      icon: 'pi pi-pen-to-square',
      visible: !s.builtin,
      command: () =>
        askName(t('templateEditor.menu.rename'), s.name, (n) => {
          s.name = library.entries[s.key]!.name = n
          toast.add(successToast(t('templateEditor.toast.renamed', { name: n })))
        }),
    },
    {
      label: t('templateEditor.menu.saveAs'),
      icon: 'pi pi-clone',
      command: () =>
        askName(t('templateEditor.menu.saveAs'), copyOf(s.kind, s.name), (n) => {
          const made = duplicate(s.key, n)
          toast.add(successToast(t('templateEditor.toast.savedAs', { name: n })))
          open(made)
        }),
    },
    { label: t('templateEditor.menu.copyUrl'), icon: 'pi pi-link', command: () => toast.add(urlToast(s.name, !!library.entries[s.key]?.fresh)) },
    { label: t('templateEditor.menu.export'), icon: 'pi pi-download', command: () => toast.add(successToast(t('templateEditor.toast.exported', { name: s.name }))) },
    {
      label: t('templateEditor.menu.discard'),
      icon: 'pi pi-times-circle',
      disabled: !s.dirty,
      command: () => {
        jump(s, s.hist[s.hist.length - 1]?.snap ?? s.origin)
        if (s.hist.length) mend(s)
        toast.add(successToast(t('templateEditor.toast.discarded')))
      },
    },
  ]
})

// Wording dialog: saves to the alerts, chat or check-in settings at once; not a draft change, not an undo step.
const packsEl = ref<InstanceType<typeof PacksDialog>>()
const wordsEl = ref<InstanceType<typeof AppDialog>>()
const SHARED = { alerts: 'templateEditor.wording.sharedAlerts', chat: 'templateEditor.wording.sharedChat', checkin: 'templateEditor.wording.sharedCheckin' }
const editing = reactive({ o: 'alerts' as Kind, kind: 'follow', label: '', def: '', value: '', chips: [] as string[], names: [] as string[] })
function openWords(o: Kind, kind: string) {
  if (o === 'checkin') {
    const key = cardText(kind)
    Object.assign(editing, { o, kind, label: t(`templateEditor.parts.${kind}`), def: t(`templateEditor.card.${key}`), value: cardContent[key], chips: CARD_FIELDS, names: [] })
  } else {
    const w = WORDS[o][kind]!
    Object.assign(editing, { o, kind, label: w.label, def: w.text, value: words[o][kind] ?? '', chips: w.fields.map(fieldLabel), names: w.fields })
  }
  wordsEl.value?.open()
}
function saveWords() {
  const value = editing.value.trim()
  if (editing.o === 'checkin') cardContent[cardText(editing.kind)] = value || editing.def
  else if (value) words[editing.o][editing.kind] = value
  else delete words[editing.o][editing.kind]
  wordsEl.value?.close()
  toast.add(successToast(t('templateEditor.wording.saved', { name: editing.label })))
}

// Ctrl+Z and Ctrl+Y; text boxes keep their own undo.
function keys(e: KeyboardEvent) {
  if (document.querySelector('dialog[open]') || !(e.ctrlKey || e.metaKey) || e.altKey) return
  if ((e.target as HTMLElement).closest?.('input:not([type="range"]):not([type="checkbox"]):not([type="color"]), textarea, select, [contenteditable]')) return
  const k = e.key.toLowerCase()
  if (k === 'z' && !e.shiftKey) {
    e.preventDefault()
    step(st.value, -1)
  } else if (k === 'y' || (k === 'z' && e.shiftKey)) {
    e.preventDefault()
    step(st.value, 1)
  }
}
// As the old file: the editor needs three columns, so the docked chat folds to its tab on each visit (not saved) and
// comes back after, unless the streamer opened it here: then what they leave stays.
const dock = useDock()
let wasOpen: boolean | undefined
let openedHere = false
watch(
  () => dock.loaded,
  (loaded) => {
    if (!loaded || wasOpen !== undefined) return
    wasOpen = dock.open
    setOpen(false)
  },
  { immediate: true },
)
watch(
  () => dock.open,
  (open) => {
    if (open && wasOpen !== undefined) openedHere = true
  },
)
onBeforeUnmount(() => {
  if (wasOpen && !openedHere) setOpen(true)
})

onMounted(() => document.addEventListener('keydown', keys))
onBeforeUnmount(() => document.removeEventListener('keydown', keys))
</script>

<style scoped>
.head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  margin-bottom: 1rem;
}

.badge {
  display: grid;
  flex: none;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 6px;
}

.title {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
  min-width: 0;
}

.end {
  display: flex;
  gap: 0.5rem;
  margin-left: auto;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.chip {
  padding: 0.125rem 0.625rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.8125rem;
}

.chip.ok {
  color: var(--p-green-400);
}

.chip.warn {
  color: var(--p-yellow-400);
}

.chip.bad {
  color: var(--p-red-400);
}

.wrap {
  container-type: inline-size;
}

.te {
  display: grid;
  grid-template-columns: 13rem minmax(0, 1fr) minmax(19rem, 24rem);
  gap: 1rem;
  align-items: start;
}

.stage-col {
  position: sticky;
  top: calc(var(--appbar-h, 0px) + 1rem);
  z-index: 1;
  min-width: 0;
}

.te > .adds-top {
  display: none;
}

/* Sticky would float over the panel below. */
@container (max-width: 960px) {
  .te {
    grid-template-columns: 13rem minmax(0, 1fr);
  }

  .panel-col {
    grid-column: 1 / -1;
  }

  .stage-col {
    position: static;
  }
}

@container (max-width: 600px) {
  .te {
    grid-template-columns: minmax(0, 1fr);
  }

  .stage-col {
    order: -1;
  }

  .te > .adds-top {
    display: flex;
    order: -2;
    justify-content: flex-end;
    padding: 0;
  }

  .side .adds > .p-button {
    display: none;
  }
}

.side {
  min-width: 0;
  padding: 0.5rem 0.75rem 0.75rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--p-content-background);
}

.banner.page:not(.error) {
  background: var(--p-surface-800);
}

/* Phones: the template's name takes the line under 返回, as the old file. */
@media (max-width: 600px) {
  .head > .title {
    flex-basis: 100%;
    order: 1;
  }

  .head > .chip,
  .head > .end {
    order: 2;
  }
}

.side h2 {
  margin: 0;
  padding: 0.75rem 0 0.25rem;
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}

.layers {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 2px;
  margin: 0;
  padding: 0;
  list-style: none;
}

.layer {
  display: flex;
  align-items: center;
  gap: 0.125rem;
  min-width: 0;
}

.pick,
.icon {
  border: 0;
  border-radius: 6px;
  background: transparent;
  color: var(--p-text-muted-color);
  font: inherit;
  cursor: pointer;
}

.pick {
  display: flex;
  flex: 1;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
  padding: 0.375rem 0.5rem;
  font-size: 0.875rem;
  text-align: left;
}

.pick span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pick:hover,
.pick[aria-pressed='true'] {
  background: var(--p-surface-800);
  color: var(--p-text-color);
}

.pick[aria-pressed='true'] {
  box-shadow: inset 2px 0 0 var(--p-primary-color);
}

.layer.off .pick {
  opacity: 0.5;
}

.icon {
  flex: none;
  width: 1.5rem;
  height: 1.75rem;
  padding: 0;
}

.icon:hover,
.icon:focus-visible {
  color: var(--p-text-color);
}

/* Moving and deleting wait for the row to be pointed at, focused or picked: all the time, they left the name no
   room. */
.layer:not(:hover, :focus-within, :has(.pick[aria-pressed='true'])) > .icon.more {
  display: none;
}

.icon:disabled {
  opacity: 0.35;
  cursor: default;
}

.adds {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0.5rem 0 0.25rem;
}

.adds h2 {
  flex: 1;
  padding: 0;
  white-space: nowrap;
}

.adds > .p-button {
  gap: 0.25rem;
  padding: 0.25rem 0.375rem;
  white-space: nowrap;
}

.banner ul {
  margin: 0.25rem 0 0;
  padding-left: 1.25rem;
}

.tpl-wide {
  width: min(36rem, 100%);
}

.tpl-small {
  width: min(28rem, 100%);
}

dt {
  margin-top: 0.75rem;
  font-weight: 700;
}

dd {
  margin: 0.25rem 0 0;
}

dd ul {
  margin: 0;
  padding-left: 1.25rem;
}

.hist {
  display: grid;
  gap: 0.25rem;
  padding: 0;
  list-style: none;
}

.hist li {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.tag {
  padding: 0 0.375rem;
  border-radius: 4px;
  background: var(--p-surface-800);
  color: var(--p-green-400);
  font-size: 0.75rem;
}

.sheet-actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
}

.sheet-actions .reset {
  margin-right: auto;
}
</style>
