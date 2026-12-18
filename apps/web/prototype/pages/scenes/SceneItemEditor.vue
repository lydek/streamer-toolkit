<template>
  <!-- Tabs only when there is more than one thing to edit. -->
  <nav v-if="tabsOf(item).length > 1" class="editor-tabs tab-row" :aria-label="t('scene.editItem', { item: item.source })">
    <button
      v-for="tab in tabsOf(item)"
      :key="tab"
      type="button"
      :aria-current="shownTab(item) === tab ? 'page' : undefined"
      @click="editorTab = tab"
    >
      <span class="tab-label" :data-label="t(`scene.tabs.${tab}`)">{{ t(`scene.tabs.${tab}`) }}</span>
    </button>
  </nav>
  <div v-if="shownTab(item) === 'layout'" class="editor-grid">
    <template v-if="item.kind === 'group'">
      <span></span>
      <span class="hint">{{ t('scene.groupBox') }}</span>
    </template>
    <!-- Locked in OBS: where it sits and how large it is stay as they are; its order still changes. -->
    <template v-if="item.locked">
      <span></span>
      <span class="locked-note">
        <i class="pi pi-lock" aria-hidden="true"></i>{{ t('scene.lockedNote') }}
        <Button :label="t('scene.unlock')" size="small" text :disabled="busy" @click="$emit('change', { locked: false })" />
      </span>
    </template>
    <template v-if="placements.get(item.id)">
      <span>{{ t('scene.position') }}</span>
      <span class="fields">
        <small>X</small>
        <InputNumber
          :model-value="round(placements.get(item.id)!.x, 1)"
          :max-fraction-digits="1"
          :disabled="busy || item.locked"
          :aria-label="t('scene.x', { item: item.source })"
          class="coord"
          @update:model-value="(x: number | null) => edited(x, round(placements.get(item.id)!.x, 1)) && place(item, { x })"
        />
        <small>Y</small>
        <InputNumber
          :model-value="round(placements.get(item.id)!.y, 1)"
          :max-fraction-digits="1"
          :disabled="busy || item.locked"
          :aria-label="t('scene.y', { item: item.source })"
          class="coord"
          @update:model-value="(y: number | null) => edited(y, round(placements.get(item.id)!.y, 1)) && place(item, { y })"
        />
        <span v-if="canvas" class="unit-note">{{ t('scene.canvasSize', { width: canvas.width, height: canvas.height }) }}</span>
      </span>
      <!-- Size on the canvas; 等比例 keeps its width ÷ height (on unless turned off). -->
      <span>{{ t('scene.size') }}</span>
      <span class="fields">
        <small>{{ t('scene.wide') }}</small>
        <InputNumber
          :model-value="Math.round(placements.get(item.id)!.width)"
          v-bind="within(Math.round(placements.get(item.id)!.width), 1)"
          :use-grouping="false"
          :disabled="busy || item.locked || !placements.get(item.id)!.width"
          :aria-label="t('scene.width', { item: item.source })"
          class="coord"
          @update:model-value="(v: number | null) => edited(v, Math.round(placements.get(item.id)!.width)) && resize(item, 'width', v)"
        />
        <Button
          :label="t('scene.ratio')"
          :icon="unlocked.has(item.id) ? 'pi pi-lock-open' : 'pi pi-lock'"
          :aria-pressed="!unlocked.has(item.id)"
          size="small"
          severity="secondary"
          :disabled="busy || item.locked"
          @click="toggleRatio(item)"
        />
        <small>{{ t('scene.tall') }}</small>
        <InputNumber
          :model-value="Math.round(placements.get(item.id)!.height)"
          v-bind="within(Math.round(placements.get(item.id)!.height), 1)"
          :use-grouping="false"
          :disabled="busy || item.locked || !placements.get(item.id)!.height"
          :aria-label="t('scene.height', { item: item.source })"
          class="coord"
          @update:model-value="(v: number | null) => edited(v, Math.round(placements.get(item.id)!.height)) && resize(item, 'height', v)"
        />
      </span>
      <span>{{ t('scene.align') }}</span>
      <span class="fields">
        <Select
          :model-value="placements.get(item.id)!.align"
          :options="ALIGNS"
          :option-label="(a: Align) => t(`scene.aligns.${a}`)"
          :disabled="busy || item.locked"
          :aria-label="t('scene.alignOf', { item: item.source })"
          @update:model-value="(align: Align) => place(item, { align })"
        />
        <span v-if="!item.group && outside(placements.get(item.id)!)" class="warn">{{ t('scene.outside') }}</span>
      </span>
      <!-- Against the canvas (inside it) or another item (outside it), once: nothing follows later. -->
      <template v-if="item.group">
        <span></span>
        <span class="hint">{{ t('scene.inGroup', { group: item.group }) }}</span>
      </template>
      <template v-if="placements.get(item.id)!.width && !item.group">
        <span>{{ t('scene.relative') }}</span>
        <!-- Where it goes, then by how much and 套用. -->
        <span class="rel">
          <span class="fields">
            <Select
              v-model="rel.ref"
              :options="refOptions(item)"
              option-label="label"
              option-value="value"
              :aria-label="t('scene.relativeRef', { item: item.source })"
              :disabled="busy || item.locked"
            />
            <SelectButton
              v-model="rel.side"
              :options="SIDES"
              :option-label="(v: Side) => t(`scene.sides.${v}`)"
              :allow-empty="false"
              :aria-label="t('scene.relativeSide')"
              :disabled="busy || item.locked"
            />
            <SelectButton
              v-model="rel.cross"
              :options="CROSSES"
              :option-label="(v: Cross) => t(`scene.crosses.${v}`)"
              :allow-empty="false"
              :aria-label="t('scene.relativeCross')"
              :disabled="busy || item.locked || rel.side === 'center'"
            />
          </span>
          <span class="fields">
            <small>{{ t('scene.offset') }}</small>
            <small>X</small>
            <InputNumber
              v-model="rel.ox"
              :max-fraction-digits="1"
              :use-grouping="false"
              :aria-label="t('scene.offsetX')"
              class="coord"
              :disabled="busy || item.locked"
            />
            <small>Y</small>
            <InputNumber
              v-model="rel.oy"
              :max-fraction-digits="1"
              :use-grouping="false"
              :aria-label="t('scene.offsetY')"
              class="coord"
              :disabled="busy || item.locked"
            />
            <Button :label="t('scene.apply')" size="small" severity="secondary" :disabled="busy || item.locked" @click="alignOnce(item)" />
          </span>
        </span>
        <span></span>
        <span class="hint">{{ t('scene.relativeHint') }}</span>
      </template>
    </template>
    <p v-else class="muted">{{ t('scene.noPlacement') }}</p>
    <!-- Order: a number counted from the front (1), or right below another item. -->
    <span>{{ t('scene.move') }}</span>
    <span class="fields">
      <label :for="`index-${item.id}`">{{ t('scene.indexBefore') }}</label>
      <InputNumber
        :input-id="`index-${item.id}`"
        :model-value="at + 1"
        :min="1"
        :max="siblings.length"
        :max-fraction-digits="0"
        :use-grouping="false"
        :disabled="busy"
        class="index"
        @update:model-value="(n: number | null) => edited(n, at + 1) && $emit('move', n - 1)"
      />
      <span>{{ t('scene.indexAfter') }}</span>
      <Select
        :model-value="null"
        :options="siblings.filter((o) => o.id !== item.id)"
        :option-label="(o: ItemRow) => o.source"
        :placeholder="t('scene.belowPick')"
        ref="belowSelect"
        :input-id="`below-${item.id}`"
        :aria-label="t('scene.belowLabel', { item: item.source })"
        :disabled="busy"
        @update:model-value="(o: ItemRow) => $emit('moveBelow', o)"
      />
      <span>{{ t('scene.belowAfter') }}</span>
    </span>
  </div>
  <!-- 變形: turn, flip, crop and fit; only the part changed is sent, the rest of OBS's transform stays. -->
  <div v-else-if="shownTab(item) === 'transform'" class="editor-grid">
    <template v-if="item.locked">
      <span></span>
      <span class="locked-note">
        <i class="pi pi-lock" aria-hidden="true"></i>{{ t('scene.lockedNote') }}
        <Button :label="t('scene.unlock')" size="small" text :disabled="busy" @click="$emit('change', { locked: false })" />
      </span>
    </template>
    <template v-if="transforms.get(item.id)">
      <span>{{ t('scene.rotation') }}</span>
      <span class="fields">
        <InputNumber
          :model-value="round(transforms.get(item.id)!.rotation, 1)"
          :max-fraction-digits="1"
          v-bind="within(round(transforms.get(item.id)!.rotation, 1), -360, 360)"
          :use-grouping="false"
          :aria-label="t('scene.rotationOf', { item: item.source })"
          :disabled="busy || item.locked"
          class="index"
          @update:model-value="(v: number | null) => edited(v, round(transforms.get(item.id)!.rotation, 1)) && transform(item, { rotation: v })"
        />
        <small>{{ t('scene.degrees') }}</small>
        <Button
          v-for="d in [0, 90, 180, 270]"
          :key="d"
          :label="`${d}°`"
          size="small"
          text
          :aria-pressed="transforms.get(item.id)!.rotation === d"
          :disabled="busy || item.locked"
          @click="transform(item, { rotation: d })"
        />
      </span>
      <span>{{ t('scene.flip') }}</span>
      <span class="fields">
        <Button
          v-for="f in (['flip_h', 'flip_v'] as const)"
          :key="f"
          :label="t(`scene.${f}`)"
          :icon="f === 'flip_h' ? 'pi pi-arrows-h' : 'pi pi-arrows-v'"
          size="small"
          severity="secondary"
          :aria-pressed="transforms.get(item.id)![f]"
          :disabled="busy || item.locked"
          @click="transform(item, { [f]: !transforms.get(item.id)![f] })"
        />
      </span>
      <span>{{ t('scene.crop') }}</span>
      <span class="fields">
        <template v-for="side in (['top', 'right', 'bottom', 'left'] as const)" :key="side">
          <span>{{ t(`scene.cropSides.${side}`) }}</span>
          <InputNumber
            :model-value="transforms.get(item.id)!.crop[side]"
            :min="0"
            :max-fraction-digits="0"
            :use-grouping="false"
            :aria-label="t('scene.cropOf', { item: item.source, side: t(`scene.cropSides.${side}`) })"
            :disabled="busy || item.locked"
            class="index"
            @update:model-value="(v: number | null) => edited(v, transforms.get(item.id)!.crop[side]) && transform(item, { crop: { ...transforms.get(item.id)!.crop, [side]: Math.max(0, v) } })"
          />
        </template>
        <small>px</small>
      </span>
      <span>{{ t('scene.bounds') }}</span>
      <span class="fields">
        <Select
          :model-value="transforms.get(item.id)!.bounds"
          :options="BOUNDS"
          :option-label="(b: BoundsKind) => t(`scene.boundsKinds.${b}`)"
          :aria-label="t('scene.boundsOf', { item: item.source })"
          :disabled="busy || item.locked"
          @update:model-value="(b: BoundsKind) => transform(item, { bounds: b })"
        />
        <span class="hint">{{ t(transforms.get(item.id)!.bounds === 'none' ? 'scene.boundsNone' : 'scene.boundsBox') }}</span>
      </span>
      <span></span>
      <span class="fields">
        <Button
          :label="t('scene.resetTransform')"
          icon="pi pi-undo"
          size="small"
          text
          :disabled="busy || item.locked"
          @click="resetTransform"
        />
      </span>
    </template>
    <p v-else class="muted">{{ t('app.loading') }}</p>
  </div>
  <!-- 來源設定: the source's own settings, shared by every scene that shows it. -->
  <div v-else-if="shownTab(item) === 'source'" class="editor-grid">
    <span></span>
    <span class="hint">{{ t('scene.sourceShared', { source: item.source }) }}</span>
    <template v-if="sources.get(item.source)">
      <template v-if="sources.get(item.source)!.family === 'other'">
        <span></span>
        <span class="muted">{{ t('scene.sourceInObs') }}</span>
      </template>
      <template v-if="sources.get(item.source)!.url_hidden">
        <span></span>
        <span class="muted">{{ t('scene.sourceUrlHidden') }}</span>
      </template>
      <!-- Browser: this Host's overlay address, the page's own size, custom CSS, shut down when hidden. -->
      <template v-if="sources.get(item.source)!.family === 'browser'">
        <template v-if="!sources.get(item.source)!.url_hidden">
          <span>{{ t('scene.src.url') }}</span>
          <InputText
            :model-value="String(field(item, 'url') ?? '')"
            :aria-label="t('scene.src.url')"
            class="wide"
            @change="(e: Event) => setField(item, 'url', (e.target as HTMLInputElement).value)"
          />
        </template>
        <span>{{ t('scene.src.pageSize') }}</span>
        <span class="fields">
          <template v-for="k in (['width', 'height'] as const)" :key="k">
            <small>{{ t(k === 'width' ? 'scene.wide' : 'scene.tall') }}</small>
            <InputNumber
              :model-value="Number(field(item, k) ?? 0)"
              v-bind="within(Number(field(item, k) ?? 0), 1, 16384)"
              :max-fraction-digits="0"
              :use-grouping="false"
              :aria-label="t(`scene.src.${k}`)"
              class="coord"
              @update:model-value="(v: number | null) => edited(v, Number(field(item, k) ?? 0)) && setField(item, k, v)"
            />
          </template>
          <span class="hint">{{ t('scene.src.pageSizeHint') }}</span>
        </span>
        <span>{{ t('scene.src.css') }}</span>
        <Textarea
          :model-value="String(field(item, 'css') ?? '')"
          :aria-label="t('scene.src.css')"
          rows="2"
          spellcheck="false"
          class="wide code"
          @change="(e: Event) => setField(item, 'css', (e.target as HTMLTextAreaElement).value)"
        />
        <span></span>
        <span class="fields">
          <Checkbox
            :model-value="Boolean(field(item, 'shutdown'))"
            :input-id="`shutdown-${item.id}`"
            binary
            @update:model-value="(v: boolean) => setField(item, 'shutdown', v)"
          />
          <label :for="`shutdown-${item.id}`">{{ t('scene.src.shutdown') }}</label>
          <Button :label="t('scene.src.refresh')" icon="pi pi-refresh" size="small" severity="secondary" @click="refreshSource(item)" />
        </span>
      </template>
      <!-- Text: what it says, its font and size, its color. -->
      <template v-else-if="sources.get(item.source)!.family === 'text'">
        <span>{{ t('scene.src.text') }}</span>
        <Textarea
          :model-value="String(field(item, 'text') ?? '')"
          :aria-label="t('scene.src.text')"
          rows="2"
          class="wide"
          @change="(e: Event) => setField(item, 'text', (e.target as HTMLTextAreaElement).value)"
        />
        <span>{{ t('scene.src.font') }}</span>
        <span class="fields" @keydown.esc.capture="faceDraft = null">
          <!-- Common fonts to pick; any other name can be typed. -->
          <!-- Typing changes the model on every key (and fires `change`); the name is sent on a pick, when the list closes (Enter) or on blur; Esc drops what was typed. -->
          <Select
            :model-value="faceDraft ?? String(fontOf(item).face ?? '')"
            :options="FONTS"
            editable
            :aria-label="t('scene.src.fontFace')"
            @update:model-value="(v: string | null) => (faceDraft = v)"
            @change="(e: { value: string | null; originalEvent?: Event | null }) => e.originalEvent?.type !== 'input' && commitFace(e.value)"
            @hide="commitFace()"
            @blur="commitFace()"
          />
          <small>{{ t('scene.size') }}</small>
          <InputNumber
            :model-value="Number(fontOf(item).size ?? 36)"
            v-bind="within(Number(fontOf(item).size ?? 36), 1, 1000)"
            :max-fraction-digits="0"
            :use-grouping="false"
            :aria-label="t('scene.src.fontSize')"
            class="index"
            @update:model-value="(v: number | null) => edited(v, Number(fontOf(item).size ?? 36)) && setField(item, 'font', { ...fontOf(item), size: v })"
          />
          <small>{{ t('scene.src.colorShort') }}</small>
          <input
            type="color"
            class="color"
            :value="textColor(item)"
            :aria-label="t('scene.src.color')"
            @change="(e: Event) => setTextColor(item, (e.target as HTMLInputElement).value)"
          />
        </span>
      </template>
      <!-- Capture and audio: choices come from OBS; the window shows only for a specific window. -->
      <template v-else-if="['video_capture', 'app_audio', 'game'].includes(sources.get(item.source)!.family)">
        <template v-for="key in listedFields(item)" :key="key">
          <span>{{ t(sources.get(item.source)!.family === 'app_audio' ? 'scene.src.app' : `scene.src.${key}`) }}</span>
          <Select
            :model-value="field(item, key)"
            :options="options.get(`${item.source}/${key}`) ?? []"
            option-label="name"
            option-value="value"
            :placeholder="t('scene.src.pick')"
            :aria-label="t(`scene.src.${key}`)"
            class="wide"
            @show="loadOptions(item, key)"
            @update:model-value="(v: unknown) => setField(item, key, v, key === 'resolution' ? { res_type: 1 } : {})"
          />
          <template v-if="sources.get(item.source)!.family === 'app_audio'">
            <span></span>
            <span class="hint">{{ t('scene.src.appHint') }}</span>
          </template>
        </template>
      </template>
      <!-- Image: its file, picked in a file window when OBS runs on this computer; elsewhere OBS changes it. -->
      <template v-else-if="sources.get(item.source)!.family === 'image'">
        <span>{{ t('scene.src.file') }}</span>
        <span class="fields">
          <!-- The prototype opens no file window, so the path stays typeable when OBS is local. -->
          <InputText
            :model-value="String(field(item, 'file') ?? '')"
            :aria-label="t('scene.src.file')"
            :readonly="!local"
            class="wide"
            @change="(e: Event) => setField(item, 'file', (e.target as HTMLInputElement).value)"
          />
          <Button
            v-if="local"
            :label="t('scene.src.pickFile')"
            icon="pi pi-folder-open"
            size="small"
            severity="secondary"
            @click="toast.add(infoToast(t('scene.src.pickFileHint')))"
          />
          <span v-if="!local" class="hint">{{ t('scene.src.fileRemote') }}</span>
        </span>
      </template>
    </template>
    <p v-else class="muted">{{ t('app.loading') }}</p>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import Textarea from 'openvue/textarea'
import { computed, ref, useTemplateRef } from 'vue'
import { useToast } from 'openvue/usetoast'
import { useI18n } from 'vue-i18n'
import { infoToast } from '../../../src/admin/toasts'
import type { Cross, Side } from '../../../src/admin/relativeAlign'
import { ALIGNS, type Align, BOUNDS, type BoundsKind, CROSSES, type ItemChange, type ItemEditor, RESET, SIDES } from './sceneItemEditor'
import type { ItemRow } from '../../../src/admin/scenes'

// The open item's editor, under its row; what it shows and changes lives in `editor`, which the page keeps.
const { item, editor, siblings } = defineProps<{
  item: ItemRow
  editor: ItemEditor
  busy: boolean
  /** The items it moves among (its scene's or group's), front first. */
  siblings: ItemRow[]
  /** OBS runs on this computer. */
  local?: boolean
}>()
defineEmits<{ change: [what: ItemChange]; move: [to: number]; moveBelow: [other: ItemRow] }>()

const belowSelect = useTemplateRef<{ $el: HTMLElement }>('belowSelect')
/** Focus the 「放到某項之後」 picker (the page calls it after opening the layout tab). */
defineExpose({ focusBelow: () => belowSelect.value?.$el.querySelector<HTMLElement>('[role="combobox"]')?.focus() })

const { t } = useI18n()
const {
  editorTab,
  tabsOf,
  shownTab,
  placements,
  canvas,
  outside,
  place,
  resize,
  unlocked,
  toggleRatio,
  rel,
  refOptions,
  alignOnce,
  transforms,
  transform,
  sources,
  field,
  fontOf,
  setField,
  textColor,
  setTextColor,
  options,
  listedFields,
  loadOptions,
  refreshSource,
} = editor
const toast = useToast()
const FONTS = ['Noto Sans TC', '微軟正黑體', 'jf open 粉圓', 'Taipei Sans TC']
// The editor's own transform() waits for OBS, keeps the shown values in step and reads the size again.
async function resetTransform() {
  if (await transform(item, RESET)) toast.add(infoToast(t('scene.transformReset', { item: item.source })))
}
const faceDraft = ref<string | null>(null)
function commitFace(value = faceDraft.value) {
  faceDraft.value = null
  if (value === null || value === String(fontOf(item).face ?? '')) return
  void setField(item, 'font', { ...fontOf(item), face: value })
}
const at = computed(() => siblings.findIndex((r) => r.id === item.id))
// OpenVue's InputNumber writes its shown text back on every blur and Enter, edited or not: only another value is a
// change. A field showing fewer digits than OBS has is given the rounded number, and one already outside its limits
// is widened to it, or the write back would be kept within them and count as a change.
const edited = (v: number | null, shown: number): v is number => v !== null && v !== shown
const within = (shown: number, min: number, max = Infinity) => ({ min: Math.min(min, shown), max: Math.max(max, shown) })
const round = (v: number, digits: number) => Number(v.toFixed(digits))
</script>

<style scoped>
/* The words beside a field (X, 寬, 偏移, px): the size and colour of the row's own label, so they do not crowd into a
   dark lump at a smaller size. */
.editor-grid small {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.rel {
  display: grid;
  gap: 0.5rem;
}

/* Its label beside the first of the two lines. */
.editor-grid > span:not([class]):has(+ .rel) {
  align-self: start;
  padding-top: 0.5rem;
}

.wide {
  width: min(100%, 28rem);
}

.code {
  font-family: ui-monospace, Consolas, monospace;
  font-size: 0.8125rem;
}

.color {
  width: 2.5rem;
  height: 2rem;
  padding: 0.125rem;
  border: 1px solid var(--p-surface-600);
  border-radius: 6px;
  background: none;
}

.hint {
  margin-top: -0.25rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.locked-note {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  color: var(--p-yellow-300);
  font-size: 0.875rem;
}

.index :deep(.p-inputnumber-input) {
  width: 4rem;
}

/* The look of every underlined tab row (`.tab-row`, style.css), a little smaller inside the editor row. */
.editor-tabs {
  margin-bottom: 0.5rem;
}

.editor-tabs button {
  padding: 0.375rem 0.75rem;
}

.editor-grid {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 0.5rem 1rem;
  align-items: center;
}

/* The labels (spans without a class; the empty ones only push a note into the second column). */
.editor-grid > span:not([class]) {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* A message instead of the position fields takes the whole row, so the pairs after it stay in their columns. */
.editor-grid > p {
  grid-column: 1 / -1;
  margin: 0;
}

/* A narrow page: each label over its fields, and the fields and notes take the whole width. */
@container view (max-width: 45rem) {
  .editor-grid {
    grid-template-columns: minmax(0, 1fr);
    gap: 0.25rem;
  }

  .editor-grid > span:empty {
    display: none;
  }

  .editor-grid > span:not([class]):not(:first-child) {
    margin-top: 0.5rem;
  }
}

.fields {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
}

.unit-note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.coord :deep(.p-inputnumber-input) {
  width: 5.5rem;
}

.warn {
  display: block;
  color: var(--p-yellow-300);
  font-size: 0.8125rem;
}

.muted {
  color: var(--p-text-muted-color);
}
</style>
