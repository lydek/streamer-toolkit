<template>
  <!-- Right: only what the selected thing has; nothing selected shows the whole template. -->
  <section class="card panel" aria-labelledby="tpl-part">
    <h2 id="tpl-part">{{ nameOf(st, sel) }}</h2>

    <!-- 位置: the alert card and custom layers move and resize as a box. -->
    <template v-if="box">
      <FormRow label="位置">
        <div class="xy">
          <label v-for="f in (['x', 'y'] as const)" :key="f"><small>{{ f.toUpperCase() }}</small><input class="p-inputtext" type="number" min="0" :value="box[f]" :aria-label="f.toUpperCase()" @change="placed($event, f)" /></label>
        </div>
      </FormRow>
      <FormRow :label="isText ? '框寬' : '大小'">
        <div class="xy">
          <label><small>寬</small><input class="p-inputtext" type="number" min="1" :value="box.w" aria-label="寬" @change="placed($event, 'w')" /></label>
          <label v-if="!isText"><small>高</small><input class="p-inputtext" type="number" min="1" :value="box.h" aria-label="高" @change="placed($event, 'h')" /></label>
          <small v-if="k.full">畫面 {{ k.w }} × {{ k.h }}</small>
        </div>
      </FormRow>
      <FormRow label="對齊">
        <div class="xy">
          <div class="align" role="group" aria-label="對齊">
            <button v-for="[where, label] in ALIGN" :key="where" type="button" :aria-label="label" :title="label" @click="withFrame((f) => align(st, f, sel!, where))"></button>
          </div>
          <label><small>邊距</small><input v-model.number="st.margin" class="p-inputtext" type="number" min="0" aria-label="邊距" /></label>
          <Button label="重設位置" text @click="withFrame((f) => resetPlace(st, f, sel!))" />
        </div>
      </FormRow>
    </template>
    <FormRow v-else-if="part?.nudge" label="位移">
      <div class="xy">
        <label v-for="f in (['x', 'y'] as const)" :key="f"><small>{{ f.toUpperCase() }}</small><input class="p-inputtext" type="number" :value="offOf(st, part.id)[f]" :aria-label="`位移 ${f.toUpperCase()}`" @change="shifted($event, f)" /></label>
        <Button label="重設位置" text @click="withFrame((f) => resetPlace(st, f, sel!))" />
      </div>
    </FormRow>

    <FormRow v-for="f in fields" :key="`${sel?.id ?? ''}-${f.d.k}`" :label="f.d.same ? `自訂${f.d.label}` : f.d.label" :label-id="`tpl-${f.d.k}`">
      <div class="xy">
        <template v-if="f.d.type === 'color'">
          <ToggleSwitch v-if="f.d.same" :model-value="!st.vals[f.d.same]" :aria-label="`自訂${f.d.label}`" @update:model-value="(on: boolean) => setVar(f.d.same!, !on)" />
          <input type="color" :value="f.value" :aria-label="f.d.label" :disabled="!!f.d.same && !!st.vals[f.d.same]" @input="f.set(text($event))" />
        </template>
        <span v-else-if="f.d.type === 'range'" class="range">
          <input type="range" :min="f.d.min" :max="f.d.max" :value="f.value" :aria-label="f.d.label" @input="f.set(Number(text($event)))" />
          <output>{{ f.value }}{{ f.d.unit }}</output>
        </span>
        <ToggleSwitch v-else-if="f.d.type === 'toggle'" :model-value="!!f.value" :aria-label="f.d.label" @update:model-value="(v: boolean) => f.set(v)" />
        <InputText v-else-if="f.d.type === 'text'" :model-value="String(f.value)" maxlength="200" :aria-label="f.d.label" @update:model-value="(v: string | undefined) => f.set(v ?? '')" />
        <template v-else>
          <Select :model-value="f.value || NONE" :options="choices(f.d)" option-label="label" option-value="value" :aria-label="f.d.label" @update:model-value="(v: string) => f.set(v === NONE ? '' : v)" />
          <Button v-if="f.d.type === 'image' || f.d.type === 'font'" label="上傳" icon="pi pi-upload" severity="secondary" @click="f.set(add(f.d.type === 'font' ? 'font' : 'image'))" />
        </template>
      </div>
    </FormRow>

    <!-- The wording is not part of the template: the row shows it and opens a dialog that saves at once. -->
    <template v-if="part?.words && st.kind !== 'checkin'">
      <template v-if="st.kind === 'chat'">
        <FormRow label="事件" label-id="tpl-wkind">
          <Select v-model="st.wordKind" :options="Object.entries(WORDS.chat).map(([value, w]) => ({ value, label: w.label }))" option-label="label" option-value="value" aria-label="事件" />
        </FormRow>
        <FormRow label="在 OBS 顯示" end>
          <ToggleSwitch :model-value="chatEvents[st.wordKind]" :aria-label="`在 OBS 聊天室顯示「${wording.label}」`" @update:model-value="showEvent" />
        </FormRow>
      </template>
      <FormRow :label="st.kind === 'chat' ? '文字' : `${wording.label}的文字`">
        <div class="xy">
          <span class="words">{{ words[st.kind][wordKind] || wording.text }}</span>
          <Button label="修改" text :aria-label="`修改「${wording.label}」的文字`" @click="emit('words', st.kind, wordKind)" />
        </div>
      </FormRow>
    </template>

    <!-- 進階樣式: structured fields the Host validates and turns into CSS. -->
    <details v-if="sel" :open="st.advOpen" @toggle="st.advOpen = ($event.target as HTMLDetailsElement).open">
      <summary>進階樣式</summary>
      <div class="adv">
        <fieldset v-for="group in ADV" :key="group.label">
          <legend>{{ group.label }}</legend>
          <template v-for="a in group.fields" :key="a.k">
            <label v-if="a.type === 'number'"><small>{{ a.short }}</small><input class="p-inputtext" type="number" :min="a.range[0]" :max="a.range[1]" :step="a.step ?? 1" :value="adv[a.k] ?? ''" placeholder="0" :aria-label="a.label" @input="setNumber($event, a.k, a.range)" @change="($event.target as HTMLInputElement).value = String(adv[a.k] ?? '')" /></label>
            <input v-else-if="a.type === 'color'" type="color" :value="adv[a.k] ?? a.def" :aria-label="a.label" @input="setAdv(a.k, text($event))" />
            <Select v-else :model-value="String(adv[a.k] ?? '') || NONE" :options="a.opts.map(([value, label]) => ({ value: value || NONE, label }))" option-label="label" option-value="value" :aria-label="a.label" @update:model-value="(v: string) => setAdv(a.k, v === NONE ? '' : v)" />
          </template>
        </fieldset>
        <FormRow v-if="!(layer && layer.type === 'image')" label="不透明度">
          <span class="range">
            <input type="range" min="0" max="100" :value="adv.op ?? 100" aria-label="不透明度" @input="setAdv('op', Number(text($event)))" />
            <output>{{ adv.op ?? 100 }}%</output>
          </span>
        </FormRow>
        <Button label="重設樣式" icon="pi pi-refresh" text :disabled="!Object.keys(adv).length" @click="resetAdv" />
      </div>
    </details>
    <div v-if="sel" class="foot">
      <Button :label="`在附加 CSS 寫這個${sel.t === 'l' ? '圖層' : '部位'}`" icon="pi pi-code" text @click="writeCss" />
    </div>

    <template v-if="!sel">
      <!-- Role looks: name color, background and an icon per role; only the fields switched on override the template. -->
      <details v-if="st.kind === 'chat'" :open="st.roleOpen" @toggle="rolesToggled">
        <summary>身分樣式</summary>
        <FormRow label="身分" label-id="tpl-role">
          <Select v-model="st.role" :options="roleOptions" option-label="label" option-value="value" option-disabled="disabled" aria-label="身分" />
        </FormRow>
        <FormRow v-for="[key, label] in ROLE_COLORS" :key="key" :label="label">
          <div class="xy">
            <ToggleSwitch :model-value="roleVars[key] != null" :aria-label="`改${label}`" @update:model-value="(on: boolean) => setRole(key, on ? st.vals[key] : undefined)" />
            <input type="color" :value="roleVars[key] ?? st.vals[key]" :aria-label="label" :disabled="roleVars[key] == null" @input="setRole(key, text($event))" />
          </div>
        </FormRow>
        <FormRow label="不透明度">
          <div class="xy">
            <ToggleSwitch :model-value="roleVars.msgAlpha != null" aria-label="改底色不透明度" @update:model-value="(on: boolean) => setRole('msgAlpha', on ? st.vals.msgAlpha : undefined)" />
            <span class="range">
              <input type="range" min="0" max="100" :value="roleVars.msgAlpha ?? st.vals.msgAlpha" aria-label="底色不透明度" :disabled="roleVars.msgAlpha == null" @input="setRole('msgAlpha', Number(text($event)))" />
              <output>{{ roleVars.msgAlpha ?? st.vals.msgAlpha }}%</output>
            </span>
          </div>
        </FormRow>
        <FormRow label="圖示" label-id="tpl-ricon">
          <div class="xy">
            <Select :model-value="st.variants[roleKey]?.icon || NONE" :options="fileChoices('不用')" option-label="label" option-value="value" aria-label="圖示" @update:model-value="(v: string) => setIcon(v === NONE ? '' : v)" />
            <Button label="上傳" icon="pi pi-upload" severity="secondary" @click="setIcon(add('image'))" />
          </div>
        </FormRow>
        <Button label="重設這個身分" icon="pi pi-refresh" text :disabled="!st.variants[roleKey]" @click="resetRole" />
      </details>

      <details :open="st.assetOpen" @toggle="st.assetOpen = ($event.target as HTMLDetailsElement).open">
        <summary>素材</summary>
        <ul class="assets">
          <li v-for="a in assets" :key="a.name">
            <i :class="a.type === 'font' ? 'pi pi-file' : 'pi pi-image'" aria-hidden="true"></i>
            <span>{{ a.name }}</span>
            <Button icon="pi pi-trash" text severity="secondary" :aria-label="inUse(st, a.name) ? `「${a.name}」使用中，不能刪除` : `刪除「${a.name}」`" :disabled="inUse(st, a.name)" @click="removeAsset(a)" />
          </li>
          <li v-if="!assets.length" class="muted">沒有素材。</li>
        </ul>
      </details>

      <details ref="cssBox">
        <summary>附加 CSS</summary>
        <textarea ref="cssField" class="p-textarea css" spellcheck="false" aria-label="附加 CSS" placeholder='[data-part="msg"] { box-shadow: 0 2px 8px #0008; }' :value="st.css" @input="typeCss"></textarea>
        <p v-if="tooBig(st.css)" role="alert" class="bad">附加 CSS 超過 64 KB，沒有套用。</p>
      </details>
      <div class="foot">
        <Button v-if="!st.builtin" label="開啟樣板資料夾" icon="pi pi-folder-open" severity="secondary" @click="info('已在檔案總管開啟樣板資料夾。')" />
        <Button label="格式說明" icon="pi pi-book" text @click="emit('help')" />
      </div>
    </template>
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref } from 'vue'
import FormRow from '../../../src/admin/FormRow.vue'
import { successToast } from '../../../src/admin/toasts'
import { align, boxOf, change, inUse, offOf, resetPlace, select, setBox, setOff, upload } from './editor'
import { FONT_OPTS, KINDS, type Layer, type Opt, STROKES, V, type Val, type Var, WORDS, type WordKind, pct, size } from './model'
import { type Measured, CUSTOM_ROLES, ROLES, keyOf, layerOf, nameOf, partOf, selQuery, tooBig } from './render'
import { type Draft, chatEvents, words } from './store'

const props = defineProps<{ state: Draft; frame: () => Measured | undefined }>()
const emit = defineEmits<{ words: [WordKind, string]; help: []; replay: [] }>()
const toast = useToast()
// The draft is shared, editable state: edit it through this, not through the prop.
const st = computed(() => props.state)

// Select shows '' as nothing chosen.
const NONE = '-'
const ALIGN: Opt[] = [['tl', '左上'], ['tc', '上方置中'], ['tr', '右上'], ['ml', '左側置中'], ['mc', '正中間'], ['mr', '右側置中'], ['bl', '左下'], ['bc', '下方置中'], ['br', '右下']]
const ROLE_COLORS: Opt[] = [['nameColor', '名字顏色'], ['textColor', '內文顏色'], ['msgBg', '底色']]

type AdvField =
  | { type: 'number'; k: string; label: string; short: string; range: [number, number]; step?: number }
  | { type: 'color'; k: string; label: string; def: string }
  | { type: 'select'; k: string; label: string; opts: Opt[] }
const num = (k: string, short: string, label: string, range: [number, number], step?: number): AdvField => ({ type: 'number', k, short, label, range, step })
const ADV: { label: string; fields: AdvField[] }[] = [
  { label: '內距', fields: [num('padY', '上下', '內距上下', [0, 200]), num('padX', '左右', '內距左右', [0, 200])] },
  { label: '外框線', fields: [num('bw', '寬', '外框線寬', [0, 40]), { type: 'color', k: 'bc', label: '外框線顏色', def: '#ffffff' }, { type: 'select', k: 'bs', label: '外框線樣式', opts: [['solid', '實線'], ['dashed', '虛線'], ['dotted', '點線']] }] },
  { label: '陰影', fields: [num('sx', 'X', '陰影 X', [-100, 100]), num('sy', 'Y', '陰影 Y', [-100, 100]), num('sb', '模糊', '陰影模糊', [0, 100]), { type: 'color', k: 'sc', label: '陰影顏色', def: '#000000' }] },
  { label: '字距', fields: [num('ls', 'px', '字距', [-10, 40])] },
  { label: '行高', fields: [num('lh', '倍', '行高', [0.8, 3], 0.1)] },
  { label: '文字對齊', fields: [{ type: 'select', k: 'ta', label: '文字對齊', opts: [['', '不變'], ['left', '靠左'], ['center', '置中'], ['right', '靠右']] }] },
  { label: '旋轉', fields: [num('rot', '度', '旋轉', [-180, 180])] },
]

const k = computed(() => KINDS[st.value.kind])
const sel = computed(() => st.value.sel)
const part = computed(() => (sel.value?.t === 'p' ? partOf(st.value, sel.value.id) : undefined))
const layer = computed(() => (sel.value?.t === 'l' ? layerOf(st.value, sel.value.id) : undefined))
const isText = computed(() => layer.value?.type === 'text')
const box = computed(() => (sel.value && (layer.value || part.value?.move) ? boxOf(st.value, sel.value) : undefined))

const text = (e: Event) => (e.target as HTMLInputElement).value
const info = (summary: string) => toast.add({ severity: 'info', summary, life: 4000 })
const withFrame = (run: (frame: Measured) => void) => {
  const frame = props.frame()
  if (frame) run(frame)
}

function placed(e: Event, field: 'x' | 'y' | 'w' | 'h') {
  const input = e.target as HTMLInputElement
  const value = Number(input.value)
  if (input.value !== '' && Number.isFinite(value)) withFrame((f) => setBox(st.value, f, sel.value!, { ...box.value!, [field]: value }, field === 'w' || field === 'h'))
  // Show the clamped value, also in the field just typed in.
  input.value = String(box.value![field])
}
function shifted(e: Event, field: 'x' | 'y') {
  const input = e.target as HTMLInputElement
  const id = part.value!.id
  const value = Number(input.value)
  if (input.value !== '' && Number.isFinite(value)) withFrame((f) => setOff(st.value, f, id, { ...offOf(st.value, id), [field]: value }))
  input.value = String(offOf(st.value, id)[field])
}

function setVar(name: string, value: Val) {
  st.value.vals[name] = value
  if (name === 'layout') st.value.off = {} // offsets were set for the other layout and would push parts off
  change(st.value)
  if (name === 'anim') emit('replay')
}
async function setLayer(name: string, value: Val) {
  const l = layer.value!
  Object.assign(l, { [name]: value })
  change(st.value)
  // New text, font or size can make it taller.
  if (l.type !== 'text') return
  await nextTick()
  withFrame((f) => setBox(st.value, f, sel.value!, { ...l }))
}

const layerVars = (l: Layer): Var[] =>
  l.type === 'image'
    ? [V('file', 'image', '圖片'), pct('opacity', '不透明度'), size('radius', '圓角', 0, Math.round(k.value.w / 8))]
    : [V('text', 'text', '內容'), V('font', 'font', '字型'), size('size', '字級', 12, Math.round(k.value.w / 8)), V('color', 'color', '顏色'), V('stroke', 'select', '效果', { opts: STROKES })]

const fields = computed(() => {
  const l = layer.value
  if (l) return layerVars(l).map((d) => ({ d, value: (l as unknown as Record<string, Val>)[d.k]!, set: (v: Val) => void setLayer(d.k, v) }))
  const defs = part.value ? part.value.vars : k.value.whole
  return defs.map((d) => ({ d, value: st.value.vals[d.k]!, set: (v: Val) => setVar(d.k, v) }))
})

const fileChoices = (none?: string) => [...(none ? [{ value: NONE, label: none }] : []), ...st.value.files.map((f) => ({ value: f, label: f }))]
const choices = (d: Var) =>
  d.type === 'image'
    ? fileChoices(d.none)
    : (d.type === 'font' ? [...FONT_OPTS, ...st.value.fonts.map((f): Opt => [f, f])] : d.opts!).map(([value, label]) => ({ value, label }))

function add(type: 'image' | 'font') {
  const file = upload(st.value, type)
  toast.add(successToast(`已把 ${file} 加進樣板。`))
  return file
}

const wordKind = computed(() => (st.value.kind === 'alerts' ? st.value.sample : st.value.wordKind))
const wording = computed(() => WORDS[st.value.kind as WordKind][wordKind.value]!)
function showEvent(on: boolean) {
  chatEvents[st.value.wordKind] = on
  toast.add(successToast(`已${on ? '開啟' : '關閉'}「${wording.value.label}」，OBS 聊天室馬上${on ? '顯示' : '不顯示'}。`))
}

const adv = computed(() => (sel.value && st.value.style[keyOf(sel.value)]) || {})
function setAdv(name: string, value: string | number) {
  const key = keyOf(sel.value!)
  const a = (st.value.style[key] ??= {})
  if (value === '') delete a[name]
  else a[name] = value
  change(st.value)
  const l = layer.value
  if (l?.type === 'text') void nextTick(() => withFrame((f) => setBox(st.value, f, sel.value!, { ...l })))
}
/** Each number is held to its range before it reaches the preview. */
function setNumber(e: Event, name: string, [min, max]: [number, number]) {
  const raw = text(e)
  const value = Number(raw)
  if (raw === '') setAdv(name, '')
  else if (Number.isFinite(value)) setAdv(name, Math.min(max, Math.max(min, value)))
}
function resetAdv() {
  delete st.value.style[keyOf(sel.value!)]
  change(st.value)
}

const cssBox = ref<HTMLDetailsElement>()
const cssField = ref<HTMLTextAreaElement>()
function typeCss(e: Event) {
  st.value.css = text(e)
  change(st.value)
}
/** Starts a rule for this part in the extra CSS, cursor inside the braces. */
async function writeCss() {
  const s = st.value
  s.css = `${s.css.trim() ? s.css.replace(/\s*$/, '\n\n') : ''}${selQuery(sel.value!)} {\n  \n}`
  change(s)
  select(s, null)
  await nextTick()
  if (!cssBox.value || !cssField.value) return
  cssBox.value.open = true
  cssField.value.value = s.css
  cssField.value.focus()
  cssField.value.setSelectionRange(s.css.length - 2, s.css.length - 2)
}

const roleKey = computed(() => `role:${st.value.role}`)
const roleVars = computed(() => st.value.variants[roleKey.value]?.vars ?? {})
const roleOptions = computed(() =>
  ROLES.map(([value, label]) => ({ value, label: `${label}${st.value.variants[`role:${value}`] ? '（已改）' : ''}`, disabled: !!CUSTOM_ROLES[value] })),
)
function editRole(edit: (variant: { vars: Record<string, Val>; icon?: string }) => void) {
  const variants = st.value.variants
  edit((variants[roleKey.value] ??= { vars: {} }))
  const x = variants[roleKey.value]!
  if (!Object.keys(x.vars).length && !x.icon) delete variants[roleKey.value]
  change(st.value)
}
const setRole = (name: string, value: Val | undefined) =>
  editRole((x) => {
    if (value === undefined) delete x.vars[name]
    else x.vars[name] = value
  })
const setIcon = (file: string) =>
  editRole((x) => {
    if (file) x.icon = file
    else delete x.icon
  })
function resetRole() {
  delete st.value.variants[roleKey.value]
  change(st.value)
}
/** While role looks are open the canvas shows every role and dims the others. */
function rolesToggled(e: Event) {
  const open = (e.target as HTMLDetailsElement).open
  if (st.value.roleOpen === open) return
  st.value.roleOpen = open
  if (open) st.value.sample = 'mix'
}

const assets = computed(() => [
  ...st.value.files.map((name) => ({ name, type: 'image' as const })),
  ...st.value.fonts.map((name) => ({ name, type: 'font' as const })),
])
function removeAsset({ name, type }: { name: string; type: 'image' | 'font' }) {
  if (inUse(st.value, name)) return
  if (type === 'font') st.value.fonts = st.value.fonts.filter((f) => f !== name)
  else st.value.files = st.value.files.filter((f) => f !== name)
  change(st.value)
  toast.add(successToast(`已刪除 ${name}。`))
}
</script>

<style scoped>
.panel {
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--p-content-background);
  container-type: inline-size;
  min-width: 0;
  padding: 1rem;
}

h2 {
  margin: 0 0 0.25rem;
}

.xy {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem 0.5rem;
  min-width: 0;
}

.xy label,
.adv label {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  min-width: 0;
}

small {
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}

/* The old editor's rows: label beside the field however narrow the panel, stacked only on a phone or under 進階. */
.panel :deep(.form-row:not(.end)) {
  grid-template-columns: 6rem minmax(0, 1fr);
  gap: 0.25rem 0.75rem;
}

.panel .adv :deep(.form-row:not(.end)) {
  grid-template-columns: minmax(0, 1fr);
}

@media (max-width: 600px) {
  .panel :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }
}

/* A picker keeps its 上傳 beside it: a long name is cut short instead. */
.xy:has(> .p-select + .p-button) {
  flex-wrap: nowrap;
}

.xy > .p-select:has(+ .p-button) {
  min-width: 0;
}

/* The button never gives up its width to a long picker name: its label stays on one line. */
.xy > .p-select + .p-button {
  flex-shrink: 0;
  white-space: nowrap;
}

input[type='number'] {
  width: 5rem;
}

input[type='color'] {
  width: 3.5rem;
  height: 2.25rem;
  padding: 0.125rem;
  border: 1px solid var(--p-surface-600);
  border-radius: 6px;
  background: transparent;
}

input:disabled {
  opacity: 0.4;
}

.range {
  display: flex;
  flex: 1;
  align-items: center;
  gap: 0.5rem;
  min-width: 8rem;
}

.range input {
  flex: 1;
  min-width: 0;
  accent-color: var(--p-primary-color);
}

.range output {
  min-width: 3.5rem;
  text-align: right;
  font-size: 0.875rem;
}

.words {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.align {
  display: grid;
  grid-template-columns: repeat(3, 1.5rem);
  gap: 2px;
}

.align button {
  height: 1.5rem;
  border: 1px solid var(--p-surface-600);
  border-radius: 3px;
  background: var(--p-surface-800);
  cursor: pointer;
}

.align button:hover {
  border-color: var(--p-primary-color);
}

details {
  margin-top: 0.5rem;
  border-top: 1px solid var(--p-surface-800);
  padding-top: 0.5rem;
}

summary {
  cursor: pointer;
  color: var(--p-text-muted-color);
}

fieldset {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.375rem 0.5rem;
  margin: 0.5rem 0 0;
  padding: 0;
  border: 0;
}

legend {
  margin-bottom: 0.25rem;
  font-size: 0.875rem;
}

.assets {
  display: grid;
  gap: 2px;
  margin: 0.5rem 0 0;
  padding: 0;
  list-style: none;
}

.assets li {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  font-size: 0.875rem;
}

.assets li span {
  flex: 1;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.muted {
  color: var(--p-text-muted-color);
}

.css {
  box-sizing: border-box;
  width: 100%;
  min-height: 8rem;
  margin-top: 0.5rem;
  font-family: ui-monospace, Consolas, monospace;
  font-size: 0.8125rem;
}

.bad {
  margin: 0.5rem 0 0;
  color: var(--p-red-400);
  font-size: 0.8125rem;
}

.foot {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  margin-top: 0.75rem;
}
</style>
