<template>
  <!-- The shared overlay template editor: click a part, drag it, keep a draft and apply it. -->
  <main>
    <header class="head">
      <Button label="返回" icon="pi pi-arrow-left" severity="secondary" @click="router.push(KINDS[st.kind].from)" />
      <span class="badge tint-blue" aria-hidden="true"><i class="pi pi-palette"></i></span>
      <div class="title">
        <h1 class="sr-only">{{ st.name }}</h1>
        <Select :model-value="st.key" :options="keysOf(st.kind).map((value) => ({ value, label: nameOfTemplate(value) }))" option-label="label" option-value="value" aria-label="樣板" @update:model-value="open" />
        <span class="muted">{{ KINDS[st.kind].name }}{{ st.builtin ? ' · 內建' : '' }}</span>
      </div>
      <span class="chip" :class="status.look" role="status">{{ status.text }}</span>
      <div class="end">
        <Button icon="pi pi-ellipsis-h" text severity="secondary" aria-label="更多" aria-haspopup="true" aria-controls="tpl-more" @click="menu?.toggle($event)" />
        <Menu id="tpl-more" ref="menu" :model="items" popup />
        <Button label="套用到 OBS" icon="pi pi-check" :disabled="status.bad || !st.dirty" @click="apply" />
      </div>
    </header>

    <p v-if="st.builtin || copiedAs === st.key" class="banner page">
      <i class="pi pi-info-circle" aria-hidden="true"></i>
      <span>{{ st.builtin ? `內建樣板不能直接改；第一次修改時會自動複製成「${copyOf(st.kind, st.name)}」。` : `已複製成「${st.name}」，改的是這份。` }}</span>
    </p>
    <div v-if="st.errors" class="banner error page" role="alert">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>
        本機檔案有問題，修好才能套用：
        <ul>
          <li><code>template.html</code> 第 14 行第 3 欄：<code>data-part="glow"</code> 沒有在 <code>template.json</code> 宣告</li>
          <li><code>template.html</code> 第 20 行第 9 欄：不能用 <code>onclick</code> 屬性</li>
        </ul>
      </span>
    </div>

    <div class="wrap">
      <div class="te">
        <!-- Stacked, the list is below the preview and the parts: its add buttons lead the page instead. -->
        <div class="adds adds-top" role="group" aria-label="加圖層">
          <Button label="圖片" icon="pi pi-plus" size="small" severity="secondary" aria-label="加圖片" :disabled="st.layers.length >= MAX_LAYERS" @click="newLayer('image')" />
          <Button label="文字" icon="pi pi-plus" size="small" severity="secondary" aria-label="加文字" :disabled="st.layers.length >= MAX_LAYERS" @click="newLayer('text')" />
        </div>
        <section ref="side" class="card side" aria-label="圖層">
          <ul class="layers">
            <li class="layer">
              <button type="button" class="pick" :aria-pressed="!st.sel" @click="select(st, null)"><i class="pi pi-sliders-h" aria-hidden="true"></i><span>整體</span></button>
            </li>
          </ul>
          <h2 id="tpl-core">部位</h2>
          <ul class="layers" aria-labelledby="tpl-core">
            <li v-for="p in KINDS[st.kind].parts" :key="p.id" class="layer" :class="{ off: !shown(p) }">
              <button type="button" class="pick" :aria-pressed="sameSel(st.sel, { t: 'p', id: p.id })" @click="select(st, { t: 'p', id: p.id })"><i :class="['pi', p.icon]" aria-hidden="true"></i><span>{{ p.label }}</span></button>
              <button type="button" class="icon" :aria-pressed="shown(p)" :aria-label="`顯示「${p.label}」`" @click="eye(p)"><i :class="['pi', shown(p) ? 'pi-eye' : 'pi-eye-slash']" aria-hidden="true"></i></button>
            </li>
          </ul>
          <!-- The add buttons sit with the heading, so they stay put as the list grows. -->
          <div class="adds">
            <h2 id="tpl-custom">圖層</h2>
            <Button label="圖片" icon="pi pi-plus" size="small" severity="secondary" aria-label="加圖片" :disabled="st.layers.length >= MAX_LAYERS" @click="newLayer('image')" />
            <Button label="文字" icon="pi pi-plus" size="small" severity="secondary" aria-label="加文字" :disabled="st.layers.length >= MAX_LAYERS" @click="newLayer('text')" />
          </div>
          <ul v-if="st.layers.length" class="layers" aria-labelledby="tpl-custom">
            <!-- Later in the list is further front, so the list shows them reversed. -->
            <li v-for="{ l, i } in shownLayers" :key="l.id" class="layer" :class="{ off: !l.visible }">
              <button type="button" class="pick" :aria-pressed="sameSel(st.sel, { t: 'l', id: l.id })" @click="select(st, { t: 'l', id: l.id })"><i :class="['pi', l.type === 'image' ? 'pi-image' : 'pi-pencil']" aria-hidden="true"></i><span :title="layerName(l)">{{ layerName(l) }}</span></button>
              <button type="button" class="icon" :aria-pressed="l.visible" :aria-label="`顯示「${layerName(l)}」`" @click="toggleLayer(l)"><i :class="['pi', l.visible ? 'pi-eye' : 'pi-eye-slash']" aria-hidden="true"></i></button>
              <button type="button" class="icon more" :aria-label="`「${layerName(l)}」往前`" :disabled="i === st.layers.length - 1" @click="order(i, 1)"><i class="pi pi-arrow-up" aria-hidden="true"></i></button>
              <button type="button" class="icon more" :aria-label="`「${layerName(l)}」往後`" :disabled="i === 0" @click="order(i, -1)"><i class="pi pi-arrow-down" aria-hidden="true"></i></button>
              <button type="button" class="icon more" :aria-label="`刪除「${layerName(l)}」`" @click="deleteLayer(l.id)"><i class="pi pi-trash" aria-hidden="true"></i></button>
            </li>
          </ul>
          <Button v-if="st.layers.length > LAYERS_FIRST" :label="allLayers ? t('shownList.less') : t('shownList.all', { n: st.layers.length })" text size="small" :aria-expanded="allLayers" @click="allLayers = !allLayers" />
        </section>
        <TemplateStage ref="stage" class="stage-col" :state="st" @words="openWords" @tall="tall = $event" />
        <TemplatePanel class="panel-col" :state="st" :frame="() => stage?.frame()" @words="openWords" @help="helpEl?.open()" @replay="stage?.replay()" />
      </div>
    </div>

    <AppDialog ref="helpEl" class="sheet tpl-wide" aria-labelledby="tpl-help">
      <h2 id="tpl-help">樣板格式</h2>
      <dl>
        <dt>檔案</dt>
        <dd>
          <ul>
            <li><code>template.json</code>：名稱、部位（<code>parts</code>）、變數（<code>vars</code>）、自訂圖層（<code>layers</code>）</li>
            <li><code>template.html</code>：用 <code>data-field</code>、<code>data-list</code>、<code>data-part</code> 標出欄位、清單和部位</li>
            <li><code>style.css</code>；<code>vars.json</code> 和 <code>layout.json</code> 由編輯器寫，<code>custom.css</code> 是附加 CSS</li>
            <li><code>layout.css</code> 由 Toolkit 依 <code>layout.json</code> 產生，手改會被覆蓋</li>
            <li>圖片（PNG、JPG、GIF、WebP）、字型（WOFF、WOFF2、TTF、OTF）、音效（MP3、OGG、WAV）</li>
          </ul>
        </dd>
        <dt>不行</dt>
        <dd><code>.js</code>、<code>&lt;script&gt;</code>、<code>on*</code> 屬性、<code>javascript:</code>、<code>&lt;iframe&gt;</code> <code>&lt;base&gt;</code> <code>&lt;meta&gt;</code>、SVG、Windows 不能用的檔名（例如 <code>CON</code>）</dd>
        <dt>聊天室</dt>
        <dd>每則訊息帶 <code>data-roles</code>（<code>broadcaster</code>、<code>moderator</code>、<code>vip</code>、<code>subscriber</code>、<code>role-&lt;id&gt;</code>）、<code>data-first</code>、<code>data-bits</code>、<code>data-highlighted</code>；事件行寫在 <code>&lt;template data-item data-kind="event"&gt;</code>，每則帶 <code>data-kind</code>。附加 CSS 可以用這些屬性選取特定身分或事件</dd>
        <dt>大小</dt>
        <dd>zip 最多 10 MB、200 個檔案，解開後最多 20 MB</dd>
        <dt>做法</dt>
        <dd>按「開啟樣板資料夾」用自己的編輯器改，存檔後預覽馬上更新；按「套用到 OBS」才會上直播</dd>
      </dl>
      <div class="sheet-actions"><Button label="關閉" autofocus @click="helpEl?.close()" /></div>
    </AppDialog>

    <AppDialog ref="histEl" class="sheet tpl-wide" aria-labelledby="tpl-hist">
      <h2 id="tpl-hist">版本</h2>
      <p class="muted">保留最近 10 次套用。還原會直接套用到 OBS。</p>
      <ul class="hist">
        <li v-for="{ h, i } in st.hist.map((h, i) => ({ h, i })).reverse()" :key="i">
          <b>{{ h.at }}</b>
          <span v-if="i === st.hist.length - 1" class="tag">OBS 正在用</span>
          <Button v-if="i !== st.hist.length - 1 || st.dirty" label="還原" text @click="restore(i)" />
        </li>
        <li v-if="!st.hist.length" class="muted">還沒套用過。</li>
      </ul>
      <div class="sheet-actions"><Button label="關閉" autofocus @click="histEl?.close()" /></div>
    </AppDialog>

    <AppDialog ref="nameEl" class="sheet tpl-small" aria-labelledby="tpl-name-title">
      <form class="stack" @submit.prevent="named">
        <h2 id="tpl-name-title">{{ naming.title }}</h2>
        <label for="tpl-name">名稱</label>
        <InputText id="tpl-name" v-model="naming.value" maxlength="40" autocomplete="off" autofocus />
        <div class="sheet-actions">
          <Button label="取消" text @click="nameEl?.close()" />
          <Button type="submit" label="確定" />
        </div>
      </form>
    </AppDialog>

    <AppDialog ref="wordsEl" class="sheet tpl-small" aria-labelledby="tpl-words-title" aria-describedby="tpl-words-note">
      <form class="stack" @submit.prevent="saveWords">
        <h2 id="tpl-words-title">「{{ editing.label }}」的文字</h2>
        <p id="tpl-words-note" class="muted">所有{{ editing.o === 'alerts' ? '特效' : '聊天室' }}樣板共用，存檔後馬上生效。</p>
        <label for="tpl-words">文字</label>
        <VarInput id="tpl-words" v-model="editing.value" :chips="editing.chips" :names="editing.names" maxlength="100" autofocus :placeholder="editing.def" />
        <div class="sheet-actions">
          <Button class="reset" label="用內建文字" text @click="editing.value = ''" />
          <Button label="取消" text @click="wordsEl?.close()" />
          <Button type="submit" label="儲存" />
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
import { MAX_LAYERS, addLayer, applied, change, jump, removeLayer, sameSel, select, step } from './editor'
import { KINDS, type Layer, type Part, WORDS, type WordKind, fieldLabel } from './model'
import { layerName, tooBig } from './render'
import TemplatePanel from './TemplatePanel.vue'
import TemplateStage from './TemplateStage.vue'
import VarInput from './VarInput.vue'
import { copyOf, draftOf, duplicate, keysOf, library, nameOfTemplate, urlToast, words } from './store'

const route = useRoute()
const router = useRouter()
const toast = useToast()

// `?t=<kind>:<id>`; a reload (or an unknown one) opens the default chat template.
const wanted = () => (typeof route.query.t === 'string' && library.entries[route.query.t] ? route.query.t : 'chat:default')
const key = ref(wanted())
watch(() => route.query.t, () => route.path === '/template-editor' && (key.value = wanted()))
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
const tall = ref(false)
const status = computed(() => {
  const s = st.value
  const big = tooBig(s.css)
  const bad = s.errors || big || tall.value
  return {
    bad,
    look: bad ? 'bad' : s.dirty ? 'warn' : 'ok',
    text: s.errors ? '檔案有錯' : big ? '附加 CSS 太大' : tall.value ? '文字超出畫面' : s.dirty ? '有未套用的變更' : '已套用',
  }
})

function apply() {
  applied(st.value)
  toast.add(successToast(`已把「${st.value.name}」套用到 OBS。`))
}

const shown = (p: Part) => (p.show ? !!st.value.vals[p.show] : !st.value.hide[p.id])
function eye(p: Part) {
  const s = st.value
  if (p.show) s.vals[p.show] = !s.vals[p.show]
  else s.hide[p.id] = !s.hide[p.id]
  change(s)
}
const { t } = useI18n()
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
function order(i: number, by: 1 | -1) {
  const list = st.value.layers
  list.splice(i + by, 0, ...list.splice(i, 1))
  change(st.value)
}
function deleteLayer(id: string) {
  removeLayer(st.value, id)
  toast.add(successToast('已刪除圖層。'))
}

const helpEl = ref<InstanceType<typeof AppDialog>>()
const histEl = ref<InstanceType<typeof AppDialog>>()
/** Restoring makes that version both the draft and what OBS shows. */
function restore(i: number) {
  const h = st.value.hist[i]!
  histEl.value?.close()
  jump(st.value, h.snap)
  applied(st.value)
  toast.add(successToast(`已還原到 ${h.at} 的版本，OBS 已更新。`))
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
    { label: '版本', icon: 'pi pi-history', visible: !s.builtin, command: () => histEl.value?.open() },
    {
      label: '重新命名',
      icon: 'pi pi-pen-to-square',
      visible: !s.builtin,
      command: () =>
        askName('重新命名', s.name, (n) => {
          s.name = library.entries[s.key]!.name = n
          toast.add(successToast(`已改名為「${n}」。`))
        }),
    },
    {
      label: '另存新樣板',
      icon: 'pi pi-clone',
      command: () =>
        askName('另存新樣板', copyOf(s.kind, s.name), (n) => {
          const made = duplicate(s.key, n)
          toast.add(successToast(`已另存成「${n}」，原樣板不變。`))
          open(made)
        }),
    },
    { label: '複製 OBS 網址', icon: 'pi pi-link', command: () => toast.add(urlToast(s.name, !!library.entries[s.key]?.fresh)) },
    { label: '匯出', icon: 'pi pi-download', command: () => toast.add(successToast(`已匯出「${s.name}.zip」。`)) },
    {
      label: '捨棄未套用的變更',
      icon: 'pi pi-times-circle',
      disabled: !s.dirty,
      command: () => {
        jump(s, s.hist[s.hist.length - 1]?.snap ?? s.origin)
        toast.add(successToast('已捨棄未套用的變更，按復原可以拿回來。'))
      },
    },
  ]
})

// Wording dialog: saves to the alerts or chat settings at once; not a draft change, not an undo step.
const wordsEl = ref<InstanceType<typeof AppDialog>>()
const editing = reactive({ o: 'alerts' as WordKind, kind: 'follow', label: '', def: '', value: '', chips: [] as string[], names: [] as string[] })
function openWords(o: WordKind, kind: string) {
  const w = WORDS[o][kind]!
  Object.assign(editing, { o, kind, label: w.label, def: w.text, value: words[o][kind] ?? '', chips: w.fields.map(fieldLabel), names: w.fields })
  wordsEl.value?.open()
}
function saveWords() {
  const value = editing.value.trim()
  if (value) words[editing.o][editing.kind] = value
  else delete words[editing.o][editing.kind]
  wordsEl.value?.close()
  toast.add(successToast(`已儲存「${editing.label}」的文字，OBS 馬上使用。`))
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
