<template>
  <!-- Right: only what the selected thing has; nothing selected shows the whole template. -->
  <section class="card panel" aria-labelledby="tpl-part">
    <h2 id="tpl-part">{{ nameOf(st, sel) }}</h2>

    <!-- 位置: the alert card and custom layers move and resize as a box. -->
    <template v-if="box">
      <FormRow :label="t('templateEditor.panel.position')">
        <div class="xy">
          <label v-for="f in (['x', 'y'] as const)" :key="f"><small>{{ f.toUpperCase() }}</small><input class="p-inputtext" type="number" min="0" :value="box[f]" :aria-label="f.toUpperCase()" @change="placed($event, f)" /></label>
        </div>
      </FormRow>
      <FormRow :label="t(isText ? 'templateEditor.panel.boxWidth' : 'templateEditor.panel.size')">
        <div class="xy">
          <label><small>{{ t('templateEditor.panel.width') }}</small><input class="p-inputtext" type="number" min="1" :value="box.w" :aria-label="t('templateEditor.panel.width')" @change="placed($event, 'w')" /></label>
          <label v-if="!isText"><small>{{ t('templateEditor.panel.height') }}</small><input class="p-inputtext" type="number" min="1" :value="box.h" :aria-label="t('templateEditor.panel.height')" @change="placed($event, 'h')" /></label>
          <small v-if="k.full">{{ t('templateEditor.panel.canvas', { w: k.w, h: k.h }) }}</small>
        </div>
      </FormRow>
      <FormRow :label="t('templateEditor.panel.align')">
        <div class="xy">
          <div class="align" role="group" :aria-label="t('templateEditor.panel.align')">
            <button v-for="[where, label] in ALIGN" :key="where" type="button" :aria-label="label" :title="label" @click="withFrame((f) => align(st, f, sel!, where))"></button>
          </div>
          <label><small>{{ t('templateEditor.panel.margin') }}</small><input v-model.number="st.margin" class="p-inputtext" type="number" min="0" :aria-label="t('templateEditor.panel.margin')" /></label>
          <Button :label="t('templateEditor.panel.resetPlace')" text @click="withFrame((f) => resetPlace(st, f, sel!))" />
        </div>
      </FormRow>
    </template>
    <FormRow v-else-if="part?.nudge" :label="t('templateEditor.panel.offset')">
      <div class="xy">
        <label v-for="f in (['x', 'y'] as const)" :key="f"><small>{{ f.toUpperCase() }}</small><input class="p-inputtext" type="number" :value="offOf(st, part.id)[f]" :aria-label="t('templateEditor.panel.offsetAxis', { axis: f.toUpperCase() })" @change="shifted($event, f)" /></label>
        <Button :label="t('templateEditor.panel.resetPlace')" text @click="withFrame((f) => resetPlace(st, f, sel!))" />
      </div>
    </FormRow>

    <!-- Which look draws the part: the template's own, or one of an imported pack, whose settings then follow. -->
    <FormRow v-if="part?.look && (st.kind !== 'checkin' || part.id !== 'stamps' || slotted(st.vals))" :label="t('templateEditor.panel.look')" label-id="tpl-look">
      <div class="xy looks">
        <Select :model-value="st.vals[part.look] || NONE" :options="looks" option-label="label" option-value="value" :aria-label="t('templateEditor.panel.look')" @update:model-value="(id: string) => setVar(part!.look!, id === NONE ? '' : id)" />
        <Button :label="t('templateEditor.panel.packs')" icon="pi pi-box" severity="secondary" @click="emit('packs')" />
      </div>
    </FormRow>

    <FormRow v-for="f in fields" :key="`${sel?.id ?? ''}-${f.d.k}`" :label="f.d.same ? t('templateEditor.panel.custom', { name: f.d.label }) : f.d.label" :label-id="`tpl-${f.d.k}`">
      <div class="xy">
        <template v-if="f.d.type === 'color'">
          <ToggleSwitch v-if="f.d.same" :model-value="!st.vals[f.d.same]" :aria-label="t('templateEditor.panel.custom', { name: f.d.label })" @update:model-value="(on: boolean) => setVar(f.d.same!, !on)" />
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
          <Button v-if="f.d.type === 'image' || f.d.type === 'font'" :label="t('templateEditor.panel.upload')" icon="pi pi-upload" severity="secondary" @click="f.set(add(f.d.type === 'font' ? 'font' : 'image'))" />
        </template>
      </div>
    </FormRow>

    <FormRow v-for="m in moments" :key="`${fxKey}-${m}`" :label="t(`templateEditor.moments.${m}`)" :label-id="`tpl-fx-${m}`">
      <div class="xy">
        <Select :model-value="fx[m]?.use ?? NONE" :options="fxChoices(m)" option-label="label" option-value="value" :aria-label="t(`templateEditor.moments.${m}`)" @update:model-value="(id: string) => pickFx(m, id)" />
        <Button v-if="fx[m]" icon="pi pi-play" text severity="secondary" :aria-label="t('templateEditor.panel.playFx', { name: t(`templateEditor.moments.${m}`) })" :title="t('templateEditor.panel.play')" @click="playFx(m)" />
      </div>
      <div v-if="fx[m]" class="xy times">
        <label v-for="[field, range] in FX_TIMES" :key="field"><small>{{ t(`templateEditor.panel.${field}`) }}</small><input class="p-inputtext" type="number" :min="range[0] / 1000" :max="range[1] / 1000" step="0.05" :value="fx[m]![field] / 1000" :aria-label="t('templateEditor.panel.fxTime', { name: t(`templateEditor.moments.${m}`), field: t(`templateEditor.panel.${field}`) })" @change="timeFx($event, m, field, range)" /><small>{{ t('templateEditor.panel.seconds') }}</small></label>
      </div>
    </FormRow>

    <!-- The wording is not part of the template: the row shows it and opens a dialog that saves at once. -->
    <FormRow v-if="part?.words && st.kind === 'checkin'" :label="t('templateEditor.panel.text')">
      <div class="xy">
        <span class="words">{{ cardContent[cardText(part.id)] }}</span>
        <Button :label="t('templateEditor.panel.edit')" text :aria-label="t('templateEditor.panel.editTextOf', { name: part.label })" @click="emit('words', st.kind, part.id)" />
      </div>
    </FormRow>
    <template v-else-if="part?.words && st.kind !== 'checkin'">
      <template v-if="st.kind === 'chat'">
        <FormRow :label="t('templateEditor.panel.event')" label-id="tpl-wkind">
          <Select v-model="st.wordKind" :options="Object.entries(WORDS.chat).map(([value, w]) => ({ value, label: w.label }))" option-label="label" option-value="value" :aria-label="t('templateEditor.panel.event')" />
        </FormRow>
        <FormRow :label="t('templateEditor.panel.showInObs')" end>
          <ToggleSwitch :model-value="chatEvents[st.wordKind]" :aria-label="t('templateEditor.panel.showEventInObs', { name: wording.label })" @update:model-value="showEvent" />
        </FormRow>
      </template>
      <FormRow :label="st.kind === 'chat' ? t('templateEditor.panel.text') : t('templateEditor.panel.textOf', { name: wording.label })">
        <div class="xy">
          <span class="words">{{ words[st.kind][wordKind] || wording.text }}</span>
          <Button :label="t('templateEditor.panel.edit')" text :aria-label="t('templateEditor.panel.editTextOf', { name: wording.label })" @click="emit('words', st.kind, wordKind)" />
        </div>
      </FormRow>
    </template>

    <!-- Shared by every card template like its two texts, so it also saves at once. -->
    <FormRow v-if="st.kind === 'checkin' && part?.id === 'stamps' && slotted(st.vals)" :label="t('cardStyle.perRow')" label-id="tpl-cols">
      <Select :model-value="cardContent.cols" :options="rowOptions" option-label="label" option-value="value" :aria-label="t('cardStyle.perRow')" @update:model-value="setCols" />
    </FormRow>

    <!-- 進階樣式: structured fields the Host validates and turns into CSS. -->
    <details v-if="sel" :open="st.advOpen" @toggle="st.advOpen = ($event.target as HTMLDetailsElement).open">
      <summary>{{ t('templateEditor.panel.advanced') }}</summary>
      <div class="adv">
        <fieldset v-for="group in ADV" :key="group.label">
          <legend>{{ group.label }}</legend>
          <template v-for="a in group.fields" :key="a.k">
            <label v-if="a.type === 'number'"><small>{{ a.short }}</small><input class="p-inputtext" type="number" :min="a.range[0]" :max="a.range[1]" :step="a.step ?? 1" :value="adv[a.k] ?? ''" placeholder="0" :aria-label="a.label" @input="setNumber($event, a.k, a.range)" @change="($event.target as HTMLInputElement).value = String(adv[a.k] ?? '')" /></label>
            <input v-else-if="a.type === 'color'" type="color" :value="adv[a.k] ?? a.def" :aria-label="a.label" @input="setAdv(a.k, text($event))" />
            <Select v-else :model-value="String(adv[a.k] ?? '') || NONE" :options="a.opts.map(([value, label]) => ({ value: value || NONE, label }))" option-label="label" option-value="value" :aria-label="a.label" @update:model-value="(v: string) => setAdv(a.k, v === NONE ? '' : v)" />
          </template>
        </fieldset>
        <FormRow v-if="!(layer && layer.type === 'image')" :label="t('templateEditor.panel.opacity')">
          <span class="range">
            <input type="range" min="0" max="100" :value="adv.op ?? 100" :aria-label="t('templateEditor.panel.opacity')" @input="setAdv('op', Number(text($event)))" />
            <output>{{ adv.op ?? 100 }}%</output>
          </span>
        </FormRow>
        <Button :label="t('templateEditor.panel.resetStyle')" icon="pi pi-refresh" text :disabled="!Object.keys(adv).length" @click="resetAdv" />
      </div>
    </details>
    <div v-if="sel" class="foot">
      <Button :label="t(sel.t === 'l' ? 'templateEditor.panel.cssForLayer' : 'templateEditor.panel.cssForPart')" icon="pi pi-code" text @click="writeCss" />
    </div>

    <template v-if="!sel">
      <!-- Role looks: name color, background and an icon per role; only the fields switched on override the template. -->
      <details v-if="st.kind === 'chat'" :open="st.roleOpen" @toggle="rolesToggled">
        <summary>{{ t('templateEditor.panel.roles') }}</summary>
        <FormRow :label="t('templateEditor.panel.role')" label-id="tpl-role">
          <Select v-model="st.role" :options="roleOptions" option-label="label" option-value="value" option-disabled="disabled" :aria-label="t('templateEditor.panel.role')" />
        </FormRow>
        <FormRow v-for="[key, label] in ROLE_COLORS" :key="key" :label="label">
          <div class="xy">
            <ToggleSwitch :model-value="roleVars[key] != null" :aria-label="t('templateEditor.panel.override', { name: label })" @update:model-value="(on: boolean) => setRole(key, on ? st.vals[key] : undefined)" />
            <input type="color" :value="roleVars[key] ?? st.vals[key]" :aria-label="label" :disabled="roleVars[key] == null" @input="setRole(key, text($event))" />
          </div>
        </FormRow>
        <FormRow :label="t('templateEditor.panel.opacity')">
          <div class="xy">
            <ToggleSwitch :model-value="roleVars.msgAlpha != null" :aria-label="t('templateEditor.panel.overrideAlpha')" @update:model-value="(on: boolean) => setRole('msgAlpha', on ? st.vals.msgAlpha : undefined)" />
            <span class="range">
              <input type="range" min="0" max="100" :value="roleVars.msgAlpha ?? st.vals.msgAlpha" :aria-label="t('templateEditor.panel.bgAlpha')" :disabled="roleVars.msgAlpha == null" @input="setRole('msgAlpha', Number(text($event)))" />
              <output>{{ roleVars.msgAlpha ?? st.vals.msgAlpha }}%</output>
            </span>
          </div>
        </FormRow>
        <FormRow :label="t('templateEditor.panel.icon')" label-id="tpl-ricon">
          <div class="xy">
            <Select :model-value="st.variants[roleKey]?.icon || NONE" :options="fileChoices(t('templateEditor.panel.noIcon'))" option-label="label" option-value="value" :aria-label="t('templateEditor.panel.icon')" @update:model-value="(v: string) => setIcon(v === NONE ? '' : v)" />
            <Button :label="t('templateEditor.panel.upload')" icon="pi pi-upload" severity="secondary" @click="setIcon(add('image'))" />
          </div>
        </FormRow>
        <Button :label="t('templateEditor.panel.resetRole')" icon="pi pi-refresh" text :disabled="!st.variants[roleKey]" @click="resetRole" />
      </details>

      <details :open="st.assetOpen" @toggle="st.assetOpen = ($event.target as HTMLDetailsElement).open">
        <summary>{{ t('templateEditor.panel.assets') }}</summary>
        <ul class="assets">
          <li v-for="a in assets" :key="a.name">
            <i :class="a.type === 'font' ? 'pi pi-file' : 'pi pi-image'" aria-hidden="true"></i>
            <span>{{ a.name }}</span>
            <Button icon="pi pi-trash" text severity="secondary" :aria-label="t(inUse(st, a.name) ? 'templateEditor.panel.inUse' : 'templateEditor.panel.delete', { name: a.name })" :disabled="inUse(st, a.name)" @click="removeAsset(a)" />
          </li>
          <li v-if="!assets.length" class="muted">{{ t('templateEditor.panel.noAssets') }}</li>
        </ul>
      </details>

      <details ref="cssBox">
        <summary>{{ t('templateEditor.panel.extraCss') }}</summary>
        <textarea ref="cssField" class="p-textarea css" spellcheck="false" :aria-label="t('templateEditor.panel.extraCss')" placeholder='[data-part="msg"] { box-shadow: 0 2px 8px #0008; }' :value="st.css" @input="typeCss"></textarea>
        <p v-if="tooBig(st.css)" role="alert" class="bad">{{ t('templateEditor.panel.cssTooBig', { max: MAX_CSS_BYTES / 1024 }) }}</p>
      </details>
      <div class="foot">
        <Button v-if="!st.builtin" :label="t('templateEditor.panel.openFolder')" icon="pi pi-folder-open" severity="secondary" @click="info(t('templateEditor.toast.folderOpened'))" />
        <Button :label="t('templateEditor.panel.formatHelp')" icon="pi pi-book" text @click="emit('help')" />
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
import { useI18n } from 'vue-i18n'
import FormRow from '../../../src/admin/FormRow.vue'
import { perRowChoices } from '../../../src/admin/perRow'
import { successToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'
import { align, boxOf, change, inUse, offOf, resetPlace, select, setBox, setOff, upload } from './editor'
import { DELAY, MS, type Moment, type Play, WHOLE, effectsFor, momentsOf, used } from './effects'
import { FONT_OPTS, KINDS, type Kind, type Layer, type Opt, STROKES, V, type Val, type Var, WORDS, type WordKind, pct, size, slotted, MAX_CSS_BYTES, tooBig } from './model'
import { looksFor } from './packs'
import { type Measured, CUSTOM_ROLES, ROLES, keyOf, layerOf, nameOf, partOf, selQuery } from './render'
import { type Draft, cardContent, cardText, chatEvents, words } from './store'

const props = defineProps<{ state: Draft; frame: () => Measured | undefined }>()
const emit = defineEmits<{ words: [Kind, string]; packs: []; help: []; replay: [Play] }>()
const toast = useToast()
const { t } = useI18n()
// The draft is shared, editable state: edit it through this, not through the prop.
const st = computed(() => props.state)

// Select shows '' as nothing chosen.
const NONE = '-'
const ALIGN: Opt[] = ['tl', 'tc', 'tr', 'ml', 'mc', 'mr', 'bl', 'bc', 'br'].map((where) => [where, t(`templateEditor.align.${where}`)])
const ROLE_COLORS: Opt[] = ['nameColor', 'textColor', 'msgBg'].map((key) => [key, t(`templateEditor.panel.${key}`)])

type AdvField =
  | { type: 'number'; k: string; label: string; short: string; range: [number, number]; step?: number }
  | { type: 'color'; k: string; label: string; def: string }
  | { type: 'select'; k: string; label: string; opts: Opt[] }
const num = (k: string, short: string, label: string, range: [number, number], step?: number): AdvField => ({ type: 'number', k, short, label, range, step })
const ADV: { label: string; fields: AdvField[] }[] = [
  { label: t('templateEditor.adv.padding'), fields: [num('padY', t('templateEditor.adv.vertical'), t('templateEditor.adv.padY'), [0, 200]), num('padX', t('templateEditor.adv.horizontal'), t('templateEditor.adv.padX'), [0, 200])] },
  { label: t('templateEditor.adv.border'), fields: [num('bw', t('templateEditor.adv.width'), t('templateEditor.adv.borderWidth'), [0, 40]), { type: 'color', k: 'bc', label: t('templateEditor.adv.borderColor'), def: '#ffffff' }, { type: 'select', k: 'bs', label: t('templateEditor.adv.borderStyle'), opts: [['solid', t('templateEditor.adv.solid')], ['dashed', t('templateEditor.adv.dashed')], ['dotted', t('templateEditor.adv.dotted')]] }] },
  { label: t('templateEditor.adv.shadow'), fields: [num('sx', 'X', t('templateEditor.adv.shadowX'), [-100, 100]), num('sy', 'Y', t('templateEditor.adv.shadowY'), [-100, 100]), num('sb', t('templateEditor.adv.blur'), t('templateEditor.adv.shadowBlur'), [0, 100]), { type: 'color', k: 'sc', label: t('templateEditor.adv.shadowColor'), def: '#000000' }] },
  { label: t('templateEditor.adv.letterSpacing'), fields: [num('ls', 'px', t('templateEditor.adv.letterSpacing'), [-10, 40])] },
  { label: t('templateEditor.adv.lineHeight'), fields: [num('lh', t('templateEditor.adv.times'), t('templateEditor.adv.lineHeight'), [0.8, 3], 0.1)] },
  { label: t('templateEditor.adv.textAlign'), fields: [{ type: 'select', k: 'ta', label: t('templateEditor.adv.textAlign'), opts: [['', t('templateEditor.adv.unchanged')], ['left', t('templateEditor.adv.left')], ['center', t('templateEditor.adv.center')], ['right', t('templateEditor.adv.right')]] }] },
  { label: t('templateEditor.adv.rotate'), fields: [num('rot', t('templateEditor.adv.degrees'), t('templateEditor.adv.rotate'), [-180, 180])] },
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
}

const fxKey = computed(() => (sel.value ? keyOf(sel.value) : WHOLE))
const moments = computed(() => momentsOf(st.value.kind, fxKey.value))
const fx = computed(() => st.value.effects[fxKey.value] ?? {})
const fxChoices = (m: Moment) => [{ value: NONE, label: t('templateEditor.vars.none') }, ...effectsFor(m, fx.value[m]?.use).map((e) => ({ value: e.id, label: e.name }))]
const FX_TIMES: ['ms' | 'delay', [number, number]][] = [['ms', MS], ['delay', DELAY]]
const playFx = (moment: Moment) => emit('replay', { only: { key: fxKey.value, moment } })
function pickFx(m: Moment, id: string) {
  const on = (st.value.effects[fxKey.value] ??= {})
  if (id === NONE) {
    delete on[m]
    if (!Object.keys(on).length) delete st.value.effects[fxKey.value]
  } else on[m] = used(id, on[m]?.delay)
  change(st.value)
  if (id !== NONE) playFx(m)
}
function timeFx(e: Event, m: Moment, field: 'ms' | 'delay', [min, max]: [number, number]) {
  const input = e.target as HTMLInputElement
  const now = fx.value[m]!
  const value = Math.round(Number(input.value) * 1000)
  if (input.value !== '' && Number.isFinite(value)) {
    now[field] = Math.min(max, Math.max(min, value))
    change(st.value)
    playFx(m)
  }
  input.value = String(now[field] / 1000)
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
    ? [V('file', 'image', t('templateEditor.vars.image')), pct('opacity', t('templateEditor.vars.opacity')), size('radius', t('templateEditor.vars.radius'), 0, Math.round(k.value.w / 8))]
    : [V('text', 'text', t('templateEditor.vars.content')), V('font', 'font', t('templateEditor.vars.font')), size('size', t('templateEditor.vars.fontSize'), 12, Math.round(k.value.w / 8)), V('color', 'color', t('templateEditor.vars.color')), V('stroke', 'select', t('templateEditor.vars.effect'), { opts: STROKES })]

const fields = computed(() => {
  const l = layer.value
  if (l) return layerVars(l).map((d) => ({ d, value: (l as unknown as Record<string, Val>)[d.k]!, set: (v: Val) => void setLayer(d.k, v) }))
  const look = part.value?.look && looksFor(part.value.id, st.value.vals[part.value.look]).find((l) => l.id === st.value.vals[part.value!.look!])
  const defs: (Var & { def?: Val })[] = [...(part.value ? part.value.vars : k.value.whole).filter((d) => !d.when || d.when(st.value.vals)), ...(look ? look.vars : [])]
  return defs.map((d) => ({ d, value: st.value.vals[d.k] ?? d.def!, set: (v: Val) => setVar(d.k, v) }))
})

const looks = computed(() => [{ value: NONE, label: t('templateEditor.panel.ownLook') }, ...looksFor(part.value!.id, st.value.vals[part.value!.look!]).map((l) => ({ value: l.id, label: l.name }))])
const fileChoices = (none?: string) => [...(none ? [{ value: NONE, label: none }] : []), ...st.value.files.map((f) => ({ value: f, label: f }))]
const choices = (d: Var) =>
  d.type === 'image'
    ? fileChoices(d.none)
    : (d.type === 'font' ? [...FONT_OPTS, ...st.value.fonts.map((f): Opt => [f, f])] : d.opts!).map(([value, label]) => ({ value, label }))

function add(type: 'image' | 'font') {
  const file = upload(st.value, type)
  toast.add(successToast(t('templateEditor.toast.added', { file })))
  return file
}

const wordKind = computed(() => (st.value.kind === 'alerts' ? st.value.sample : st.value.wordKind))
const wording = computed(() => WORDS[st.value.kind as WordKind][wordKind.value]!)
function showEvent(on: boolean) {
  chatEvents[st.value.wordKind] = on
  toast.add(successToast(t(on ? 'templateEditor.toast.eventOn' : 'templateEditor.toast.eventOff', { name: wording.value.label })))
}

// As it was on opening: another choice does not take it off the list.
const savedCols = cardContent.cols
const rowOptions = computed(() =>
  perRowChoices(cardContent.slots, limits.checkin.cardPerRowMax, savedCols).map((n) => ({ value: n, label: t('cardStyle.perRowOption', { n, rows: Math.ceil(cardContent.slots / n) }, Math.ceil(cardContent.slots / n)) })),
)
function setCols(cols: number) {
  cardContent.cols = cols
  toast.add(successToast(t('cardStyle.saved')))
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
  ROLES.map(([value, label]) => ({ value, label: st.value.variants[`role:${value}`] ? t('templateEditor.panel.roleChanged', { name: label }) : label, disabled: !!CUSTOM_ROLES[value] })),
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
  toast.add(successToast(t('templateEditor.toast.removed', { file: name })))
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

/* 時間 and 延遲 under the effect they belong to. */
.times {
  margin-top: 0.375rem;
}

small {
  white-space: nowrap;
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

/* A look is named with its pack: the button goes below rather than cut that short. */
.xy.looks:has(> .p-select + .p-button) {
  flex-wrap: wrap;
}

.xy > .p-select:has(+ .p-button) {
  min-width: 0;
}

/* The button never gives up its width to a long picker name: its label stays on one line. */
.xy > .p-select + .p-button {
  flex-shrink: 0;
  white-space: nowrap;
}

/* Four digits beside the browser's own arrows. */
input[type='number'] {
  width: 5.5rem;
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
