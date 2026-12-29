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
  <div v-if="shownTab(item) === 'layout'" :key="refused" class="arrange">
    <ItemMap v-if="map" class="map" :label="t('scene.map', { item: item.source })" v-bind="map" :movable="!busy && !item.locked" @grab="grab" @move="drag" @drop="drop" @cancel="dragged = null">
      <template v-if="canvas && !item.group" #default>{{ t('scene.canvasSize', { width: canvas.width, height: canvas.height }) }}</template>
    </ItemMap>
    <div class="editor-grid">
      <SelectButton
        v-if="parts.length > 1"
        v-model="part"
        class="parts"
        :options="parts"
        :option-label="(p: EditorPart) => t(`scene.parts.${p}`)"
        :allow-empty="false"
        :aria-label="t('scene.editItem', { item: item.source })"
      />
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
        <template v-if="item.group">
          <span></span>
          <span class="hint">{{ t('scene.inGroup', { group: item.group }) }}</span>
        </template>
        <div class="part" :class="{ on: part === 'align' }">
          <!-- To a part of the canvas, inside its edges, or beside another item; once: nothing follows later. -->
          <template v-if="placements.get(item.id)!.width && !item.group">
            <span>{{ t('scene.toCanvas') }}</span>
            <div class="nine" role="group" :aria-label="t('scene.toCanvas')" @mouseleave="over = null" @focusout="over = null">
              <button
                v-for="a in ALIGNS"
                :key="a"
                type="button"
                :aria-label="t(`scene.aligns.${a}`)"
                :disabled="busy || item.locked"
                @mouseenter="over = onCanvas(a)"
                @focus="over = onCanvas(a)"
                @click="alignOnce(item, onCanvas(a))"
              ></button>
            </div>
            <span>{{ t('scene.relative') }}</span>
            <span class="rel">
              <span class="fields">
                <Select
                  v-model="rel.ref"
                  :options="refOptions(item)"
                  option-label="label"
                  option-value="value"
                  :placeholder="t('scene.belowPick')"
                  :aria-label="t('scene.relativeRef', { item: item.source })"
                  :disabled="busy || item.locked"
                />
              </span>
              <span v-if="rel.ref" class="fields">
                <!-- The other item, and the places around it. -->
                <span class="around" role="group" :aria-label="t('scene.relativeSide')" @mouseleave="over = null" @focusout="over = null">
                  <span class="it"></span>
                  <button
                    v-for="s in AROUND"
                    :key="`${s.side} ${s.cross}`"
                    type="button"
                    :class="[s.side, s.cross]"
                    :style="{ gridArea: `${s.row} / ${s.col}` }"
                    :aria-label="spotName(s)"
                    :aria-pressed="rel.side === s.side && (s.side === 'center' || rel.cross === s.cross)"
                    :disabled="busy || item.locked"
                    @mouseenter="over = { ...(rel as Goal), side: s.side, cross: s.cross }"
                    @focus="over = { ...(rel as Goal), side: s.side, cross: s.cross }"
                    @click="Object.assign(rel, { side: s.side, cross: s.cross })"
                  ></button>
                </span>
                <span class="fields">
                  <small>{{ t('scene.offset') }}</small>
                  <span class="pair">
                    <small>X</small>
                    <NumberBox
                      v-model="rel.ox"
                      :max-fraction-digits="1"
                      :use-grouping="false"
                      :aria-label="t('scene.offsetX')"
                      class="coord"
                      :disabled="busy || item.locked"
                    />
                  </span>
                  <span class="pair">
                    <small>Y</small>
                    <NumberBox
                      v-model="rel.oy"
                      :max-fraction-digits="1"
                      :use-grouping="false"
                      :aria-label="t('scene.offsetY')"
                      class="coord"
                      :disabled="busy || item.locked"
                    />
                  </span>
                  <Button :label="t('scene.moveThere')" size="small" :disabled="busy || item.locked" @click="alignOnce(item, { ...(rel as Goal) })" />
                </span>
              </span>
            </span>
          </template>
        </div>
        <div class="part" :class="{ on: part === 'place' }">
          <span>{{ t('scene.position') }}</span>
          <span class="fields">
            <span class="pair">
              <small>X</small>
              <NumberBox
                :model-value="round((dragged ?? placements.get(item.id)!).x, 1)"
                :max-fraction-digits="1"
                :disabled="busy || item.locked"
                :aria-label="t('scene.x', { item: item.source })"
                class="coord"
                :save="(x: number) => place(item, { x })"
              />
            </span>
            <span class="pair">
              <small>Y</small>
              <NumberBox
                :model-value="round((dragged ?? placements.get(item.id)!).y, 1)"
                :max-fraction-digits="1"
                :disabled="busy || item.locked"
                :aria-label="t('scene.y', { item: item.source })"
                class="coord"
                :save="(y: number) => place(item, { y })"
              />
            </span>
            <!-- Where on the item X and Y are measured from: the dot on the map. The item stays where it is. -->
            <span class="pair">
              <small>{{ t('scene.align') }}</small>
              <Select
                :model-value="placements.get(item.id)!.align"
                :options="ALIGNS"
                :option-label="(a: Align) => t(`scene.aligns.${a}`)"
                :disabled="busy || item.locked"
                :aria-label="t('scene.alignOf', { item: item.source })"
                @update:model-value="(align: Align) => anchor(item, align)"
              />
            </span>
            <span v-if="!item.group && outside(placements.get(item.id)!)" class="warn">{{ t('scene.outside') }}</span>
          </span>
          <!-- Size on the canvas; 等比例 keeps its width ÷ height (on unless turned off). -->
          <span>{{ t('scene.size') }}</span>
          <span class="fields">
            <span class="pair">
              <small>{{ t('scene.wide') }}</small>
              <NumberBox
                :model-value="Math.round(placements.get(item.id)!.width)"
                v-bind="within(Math.round(placements.get(item.id)!.width), 1)"
                :use-grouping="false"
                :disabled="busy || item.locked || !placements.get(item.id)!.width"
                :aria-label="t('scene.width', { item: item.source })"
                class="coord"
                :save="(v: number) => resize(item, 'width', v)"
              />
            </span>
            <Button
              :label="t('scene.ratio')"
              :icon="unlocked.has(item.id) ? 'pi pi-lock-open' : 'pi pi-lock'"
              :aria-pressed="!unlocked.has(item.id)"
              size="small"
              severity="secondary"
              :disabled="busy || item.locked"
              @click="toggleRatio(item)"
            />
            <span class="pair">
              <small>{{ t('scene.tall') }}</small>
              <NumberBox
                :model-value="Math.round(placements.get(item.id)!.height)"
                v-bind="within(Math.round(placements.get(item.id)!.height), 1)"
                :use-grouping="false"
                :disabled="busy || item.locked || !placements.get(item.id)!.height"
                :aria-label="t('scene.height', { item: item.source })"
                class="coord"
                :save="(v: number) => resize(item, 'height', v)"
              />
            </span>
          </span>
        </div>
        <div class="part" :class="{ on: part === 'turn' }">
          <!-- Turn, flip, crop and fit: only the part changed is sent, the rest of OBS's transform stays. -->
          <template v-if="turnable && transforms.get(item.id)">
            <span>{{ t('scene.rotation') }}</span>
            <span class="fields">
              <span class="pair">
                <NumberBox
                  :model-value="round(transforms.get(item.id)!.rotation, 1)"
                  :max-fraction-digits="1"
                  v-bind="within(round(transforms.get(item.id)!.rotation, 1), -360, 360)"
                  :use-grouping="false"
                  :aria-label="t('scene.rotationOf', { item: item.source })"
                  :disabled="busy || item.locked"
                  class="index"
                  :save="(v: number) => transform(item, { rotation: v })"
                />
                <small>{{ t('scene.degrees') }}</small>
              </span>
              <span class="turns">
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
            </span>
            <span>{{ t('scene.flip') }}</span>
            <span class="fields flips">
              <Button
                v-for="f in (['flip_h', 'flip_v'] as const)"
                :key="f"
                :label="t(`scene.${f}`)"
                :icon="f === 'flip_h' ? 'pi pi-arrows-h' : 'pi pi-arrows-v'"
                size="small"
                severity="secondary"
                :aria-pressed="transforms.get(item.id)![f]"
                :disabled="busy || item.locked"
                @click="transform(item, (now) => ({ [f]: !now[f] }))"
              />
            </span>
            <span>{{ t('scene.crop') }}</span>
            <span class="fields">
              <!-- Two and two when they do not fit on one line. -->
              <span v-for="sides in ([['top', 'bottom'], ['left', 'right']] as const)" :key="sides[0]" class="pair">
                <template v-for="side in sides" :key="side">
                  <small>{{ t(`scene.cropSides.${side}`) }}</small>
                  <NumberBox
                    :model-value="transforms.get(item.id)!.crop[side]"
                    :min="0"
                    :max-fraction-digits="0"
                    :use-grouping="false"
                    :aria-label="t('scene.cropOf', { item: item.source, side: t(`scene.cropSides.${side}`) })"
                    :disabled="busy || item.locked"
                    class="index"
                    :save="(v: number) => transform(item, (now) => ({ crop: { ...now.crop, [side]: Math.max(0, v) } }))"
                  />
                </template>
              </span>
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
        </div>
      </template>
      <p v-else class="muted">{{ t('scene.noPlacement') }}</p>
      <div class="part" :class="{ on: part === 'order' }">
        <!-- Order: a number counted from the front (1), or right below another item. -->
        <span>{{ t('scene.move') }}</span>
        <span class="fields">
          <label :for="`index-${item.id}`">{{ t('scene.indexBefore') }}</label>
          <NumberBox
            :input-id="`index-${item.id}`"
            :model-value="at + 1"
            :min="1"
            :max="siblings.length"
            :max-fraction-digits="0"
            :use-grouping="false"
            :disabled="busy"
            class="index"
            :save="(n: number) => move(n - 1)"
          />
          <span>{{ t('scene.indexAfter') }}</span>
          <span class="pair">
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
        </span>
      </div>
    </div>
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
            <NumberBox
              :model-value="Number(field(item, k) ?? 0)"
              v-bind="within(Number(field(item, k) ?? 0), 1, 16384)"
              :max-fraction-digits="0"
              :use-grouping="false"
              :aria-label="t(`scene.src.${k}`)"
              class="coord"
              :save="(v: number) => setField(item, k, v)"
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
          <NumberBox
            :model-value="Number(fontOf(item).size ?? 36)"
            v-bind="within(Number(fontOf(item).size ?? 36), 1, 1000)"
            :max-fraction-digits="0"
            :use-grouping="false"
            :aria-label="t('scene.src.fontSize')"
            class="index"
            :save="(v: number) => setField(item, 'font', { ...fontOf(item), size: v })"
          />
          <small>{{ t('scene.src.colorShort') }}</small>
          <input
            type="color"
            class="color"
            :value="textColor(item)"
            :aria-label="t('scene.src.color')"
            @input="(e: Event) => pickTextColor(item, (e.target as HTMLInputElement).value)"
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
      <!-- Image: its file, typed in or picked in a file window when OBS runs on this computer; elsewhere OBS changes it. -->
      <template v-else-if="sources.get(item.source)!.family === 'image'">
        <span>{{ t('scene.src.file') }}</span>
        <span class="fields">
          <InputText
            :model-value="String(field(item, 'file') ?? '')"
            :aria-label="t('scene.src.file')"
            :readonly="!local"
            class="wide"
            @change="(e: Event) => setField(item, 'file', (e.target as HTMLInputElement).value)"
          />
          <Button v-if="local && canPickFile" :label="t('scene.src.pickFile')" icon="pi pi-folder-open" size="small" severity="secondary" @click="pickFile(item)" />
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
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import Textarea from 'openvue/textarea'
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import { useToast } from 'openvue/usetoast'
import { useI18n } from 'vue-i18n'
import { infoToast } from './toasts'
import { useFilePicker } from './filePicker'
import { type Cross, type Side, boxOf } from './relativeAlign'
import ItemMap from './ItemMap.vue'
import { ALIGNS, AROUND, type Align, BOUNDS, type BoundsKind, type EditorPart, type Goal, type ItemChange, type ItemEditor, RESET, extentOf, flips, onCanvas, snapped } from './sceneItemEditor'
import type { ItemRow } from './scenes'
import NumberBox from './NumberBox.vue'

// The open item's editor, under its row; what it shows and changes lives in `editor`, which the page keeps.
const { item, editor, siblings } = defineProps<{
  item: ItemRow
  editor: ItemEditor
  busy: boolean
  /** The items it moves among (its scene's or group's), front first. */
  siblings: ItemRow[]
  /** OBS runs on this computer. */
  local?: boolean
  /** Moves the item to a place counted from 0; done once OBS has it there. */
  move: (to: number) => Promise<void>
}>()
defineEmits<{ change: [what: ItemChange]; moveBelow: [other: ItemRow] }>()

const belowSelect = useTemplateRef<{ $el: HTMLElement }>('belowSelect')
/** Focus the 「放到某項之後」 picker (the page calls it after opening the layout tab). */
defineExpose({
  focusBelow: async () => {
    editorPart.value = 'order'
    await nextTick()
    belowSelect.value?.$el.querySelector<HTMLElement>('[role="combobox"]')?.focus()
  },
})

const { t } = useI18n()
const {
  editorTab,
  editorPart,
  refused,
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
  pointFor,
  alignOnce,
  anchor,
  transforms,
  readTurns,
  transform,
  sources,
  field,
  fontOf,
  setField,
  textColor,
  pickTextColor,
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
const { canPick: canPickFile, pick } = useFilePicker('pick_image_file')
async function pickFile(row: ItemRow) {
  const file = await pick()
  if (file) void setField(row, 'file', file)
}
const at = computed(() => siblings.findIndex((r) => r.id === item.id))

// Without a size there is nothing to turn, unless it was cropped away: then the crop has to stay in reach.
const turnable = computed(
  () => item.kind !== 'group' && (!!placements.value.get(item.id)?.width || Object.values(transforms.value.get(item.id)?.crop ?? {}).some((side) => side > 0)),
)
// The parts that have something in them for this item; the one shown in a small window.
const parts = computed(() => {
  const own = placements.value.get(item.id)
  const all: [EditorPart, boolean][] = [
    ['align', !!own?.width && !item.group],
    ['place', !!own],
    ['turn', turnable.value],
    ['order', true],
  ]
  return all.flatMap(([p, has]) => (has ? [p] : []))
})
const part = computed({
  get: () => (parts.value.includes(editorPart.value) ? editorPart.value : parts.value[0]),
  set: (p) => (editorPart.value = p),
})

// The map shows where the place under the pointer or the keyboard would put the item, else the one picked beside another item.
const over = ref<Goal | null>(null)
const goal = computed(() => over.value ?? (rel.value.ref ? (rel.value as Goal) : undefined))
// The item dragged on the map: only shown here until it is let go, then sent to OBS once and kept until OBS has it.
const dragged = ref<{ x: number; y: number } | null>(null)
let start: Parameters<typeof extentOf>[0] | undefined
const map = computed(() => {
  const saved = placements.value.get(item.id)
  if (!saved?.width || !canvas.value) return
  const own = { ...saved, ...dragged.value }
  const boxed = siblings.flatMap((o) => {
    const p = placements.value.get(o.id)
    // shortcut: an item not opened, picked or dragged past yet is drawn unturned (the positions read do not say how it is
    // turned), until the Host sends that along.
    return p?.width ? [{ id: o.id, shown: o.enabled, ...shapeOf(p, transforms.value.get(o.id)) }] : []
  })
  // A group's items are placed in the group's own coordinates: what they cover together stands for the canvas.
  const left = Math.min(...boxed.map((o) => o.extent.left))
  const top = Math.min(...boxed.map((o) => o.extent.top))
  const frame = item.group
    ? {
        left,
        top,
        width: Math.max(...boxed.map((o) => o.extent.left + o.extent.width)) - left,
        height: Math.max(...boxed.map((o) => o.extent.top + o.extent.height)) - top,
      }
    : { left: 0, top: 0, ...canvas.value }
  const tr = transforms.value.get(item.id)
  const to = goal.value && pointFor(item, goal.value)
  return {
    frame,
    others: boxed.filter((o) => o.shown && o.id !== item.id),
    current: shapeOf(own, tr),
    point: { x: own.x, y: own.y },
    reference: boxed.find((o) => String(o.id) === goal.value?.ref),
    target: to && (to.x !== own.x || to.y !== own.y) ? shapeOf({ ...own, ...to }, tr) : undefined,
  }
})
function grab() {
  const own = placements.value.get(item.id)
  start = own && { ...own, ...dragged.value }
  void readTurns(siblings.filter((o) => o.enabled && o.id !== item.id && placements.value.get(o.id)?.width))
}
function drag(by: { x: number; y: number }, near: number) {
  if (!start || !map.value) return
  const { frame, others } = map.value
  const box = extentOf(start, transforms.value.get(item.id) ?? RESET)
  const along = (side: 'left' | 'top', size: 'width' | 'height', moved: number) => {
    // Only the ones whose turn is known: else their edges may be somewhere else.
    const edges = [frame, ...others.filter((o) => transforms.value.has(o.id)).map((o) => o.extent)].flatMap((b) => [b[side], b[side] + b[size]])
    const to = snapped(box[side] + moved, box[size], edges, frame[side] + frame[size] / 2, near)
    // Never wholly out of sight, where it could not be taken hold of again.
    return Math.min(frame[side] + frame[size] - near, Math.max(frame[side] - box[size] + near, to)) - box[side]
  }
  dragged.value = { x: Math.round(start.x + along('left', 'width', by.x)), y: Math.round(start.y + along('top', 'height', by.y)) }
}
async function drop() {
  const to = dragged.value
  if (!to || !start) return
  // Locked in OBS while it was dragged.
  if (item.locked) return void (dragged.value = null)
  if (to.x !== start.x || to.y !== start.y) await place(item, to)
  if (dragged.value === to) dragged.value = null
}
function shapeOf(p: Parameters<typeof extentOf>[0], tr = RESET) {
  const turned = tr.rotation % 360 !== 0 || tr.flip_h || tr.flip_v
  return {
    box: boxOf(p, p),
    extent: extentOf(p, tr),
    turn: turned ? `translate(${p.x} ${p.y}) rotate(${tr.rotation}) scale(${flips(tr).join(' ')}) translate(${-p.x} ${-p.y})` : undefined,
  }
}
const spotName = ({ side, cross }: { side: Side; cross: Cross }) =>
  side === 'center'
    ? t('scene.sides.center')
    : t('scene.spot', { side: t(`scene.sides.${side}`), along: t(`scene.${side === 'left' || side === 'right' ? 'crossesDown' : 'crossesAcross'}.${cross}`) })
// OpenVue's InputNumber writes its shown text back on every blur and Enter, edited or not, and NumberBox saves only
// another value. A field showing fewer digits than OBS has is given the rounded number, and one already outside its
// limits is widened to it, or the write back would be kept within them and count as a change.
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

/* The map beside the fields when both fit, else above them. */
.arrange {
  display: flex;
  flex-wrap: wrap;
  align-items: start;
  gap: 1rem 1.5rem;
}

.arrange > .map {
  flex: 1 1 16rem;
  max-width: 26rem;
}

.arrange > .editor-grid {
  flex: 2 1 25.5rem;
  align-content: start;
  min-width: 0;
}

.rel {
  display: grid;
  gap: 0.5rem;
}

.pair {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.turns {
  display: inline-flex;
}

/* How the item is turned and flipped now: the map's plain box cannot show a flip. */
:is(.turns, .flips) > [aria-pressed='true'] {
  border-color: var(--p-primary-color);
  background: color-mix(in srgb, var(--p-primary-color) 20%, transparent);
  color: var(--p-primary-color);
}

/* The map stays in sight while the fields scroll: below the app bar where the page scrolls, at the pane's top where the
   pane does (Page's items-pane), and below the list's head where it has one. */
.arrange {
  --bar: var(--appbar-h, 0px);
}

@media (min-height: 560px) {
  @container items-pane (min-width: 0) {
    .arrange {
      --bar: 0px;
    }
  }
}

.arrange > .map {
  position: sticky;
  top: calc(var(--bar) + 3rem);
  z-index: 1;
}

/* Above the fields: over the whole width, as they pass under it, and at most about a third of the room. */
@container view (max-width: 45rem) {
  .arrange > .map {
    top: var(--bar);
    flex-basis: 100%;
    max-width: none;
    padding-block: 0.25rem;
    background: var(--p-surface-900);
  }

  .arrange > .map :deep(svg) {
    max-width: 26rem;
    max-height: min(16rem, (100vh - var(--appbar-h, 0px) - 4rem) * 0.35);
  }

  /* Going back by keyboard, a field stops below the map instead of under it. */
  .arrange > .editor-grid :deep(:is(input, button, [role='combobox'])) {
    scroll-margin-top: calc(var(--bar) + 16rem);
  }
}

/* The canvas in nine parts; the other item with the places around it, each block against the edge it would touch. */
.nine,
.around {
  display: grid;
  grid-template-columns: repeat(3, 2.75rem);
  grid-auto-rows: minmax(1.75rem, auto);
  justify-self: start;
}

.nine {
  border: 1px solid var(--p-surface-500);
  border-radius: 4px;
}

.around {
  grid-template-columns: repeat(5, minmax(0, 1fr));
  width: min(100%, 13.75rem);
}

.around .it {
  grid-area: 2 / 2 / 5 / 5;
  border: 1.5px solid var(--p-text-color);
  background: color-mix(in srgb, var(--p-text-color) 12%, transparent);
}

:is(.nine, .around) button {
  display: grid;
  place-items: center;
  padding: 0;
  border: 0;
  border-radius: 3px;
  background: none;
  color: var(--p-text-muted-color);
  cursor: pointer;
}

:is(.nine, .around) button::before {
  width: 0.75rem;
  height: 0.5rem;
  border-radius: 2px;
  background: currentcolor;
  content: '';
}

.around button {
  padding: 0.125rem;
}

.around button::before {
  width: 1.25rem;
  height: 0.75rem;
}

.around .top {
  align-items: end;
}

.around .bottom {
  align-items: start;
}

.around .left {
  justify-items: end;
}

.around .right {
  justify-items: start;
}

.around :is(.top, .bottom).start {
  justify-items: start;
}

.around :is(.top, .bottom).end {
  justify-items: end;
}

.around :is(.left, .right).start {
  align-items: start;
}

.around :is(.left, .right).end {
  align-items: end;
}

:is(.nine, .around) button:not(:disabled):is(:hover, :focus-visible) {
  background: var(--p-surface-800);
  color: var(--p-primary-color);
}

/* The place picked: filled, the others only outlined. */
.around button:not([aria-pressed='true'])::before {
  border: 1.5px solid currentcolor;
  background: none;
}

.around button[aria-pressed='true'] {
  color: var(--p-primary-color);
}

:is(.nine, .around) button:disabled {
  opacity: 0.5;
  cursor: default;
}

/* A label beside fields that wrap stays by their first line. */
@container view (min-width: 45.0625rem) {
  .arrange :is(.editor-grid, .part) > span:not([class]) {
    align-self: start;
    padding-top: 0.5rem;
  }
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

/* All parts at once, their rows in the one grid. */
.part {
  display: contents;
}

.parts {
  display: none;
  grid-column: 1 / -1;
  justify-self: start;
  margin-bottom: 0.25rem;
}

/* A window too narrow or too short for all of them: one at a time, so the map stays in sight above it (or beside it).
   The same rules twice: a container query and a media query cannot share one block. */
@container view (max-width: 45rem) {
  .parts {
    display: inline-flex;
  }

  .part:not(.on) {
    display: none;
  }
}

@media (max-height: 559.98px) {
  .parts {
    display: inline-flex;
  }

  .part:not(.on) {
    display: none;
  }
}

/* The labels (spans without a class; the empty ones only push a note into the second column). */
:is(.editor-grid, .part) > span:not([class]) {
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

  :is(.editor-grid, .part) > span:empty {
    display: none;
  }

  :is(.editor-grid, .part) > span:not([class]):not(:first-child) {
    margin-top: 0.5rem;
  }
}

.fields {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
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
