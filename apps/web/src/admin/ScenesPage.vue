<template>
  <FullPage class="scenes-page" tile="scene" :status="state?.scene ? t('scene.current', { scene: state.scene }) : undefined">
    <template v-if="state && obsReady(state)" #actions>
      <span class="switch">
        <ToggleSwitch
          input-id="studio-mode"
          :model-value="switches.of('studio', !!state.studioMode)"
          :disabled="studioBusy"
          @update:model-value="switchStudio"
        />
        <label for="studio-mode">{{ t('scene.studio') }}</label>
      </span>
    </template>
    <p v-if="live.status === 'loading'">{{ t('app.loading') }}</p>
    <!-- OBS down: the page's notice (FullPage) says so; nothing more here. -->
    <template v-else-if="!obsReady(state) && servicesDown.obs" />
    <p v-else-if="!obsReady(state)" role="status">
      {{ t('scene.notConnected') }}
      <RouterLink to="/settings/connections#obs">{{ t('scene.connect') }}</RouterLink>
    </p>
    <!-- Two panes that scroll on their own (wide and tall enough): scenes on the left, the edited scene's items on the
         right, so a long list on either side never pushes the other out of reach. -->
    <div v-else class="scene-panes">
      <section class="stack pane" aria-labelledby="scene-list">
        <h2 id="scene-list">{{ t('scene.scenes') }}</h2>
        <!-- Studio mode: the preview and the scene on air side by side, with the transition between them. -->
        <div v-if="state.studioMode" class="studio-bar">
          <div class="slot preview"><small>{{ t('scene.preview') }}</small><b>{{ state.preview ?? EMPTY }}</b></div>
          <Select
            v-model="transition"
            class="pick"
            :options="state.transitions ?? []"
            :aria-label="t('scene.transitionKind')"
            :disabled="studioBusy"
          />
          <Button
            class="take"
            :label="t('scene.transition')"
            icon="pi pi-arrow-right"
            :disabled="studioBusy || !state.preview"
            @click="studio(() => transitionNow(transition ?? undefined))"
          />
          <div class="slot live"><small>{{ t('scene.onAir') }}</small><b>{{ state.scene ?? EMPTY }}</b></div>
        </div>
        <p v-if="state.studioMode" class="muted">{{ t('scene.studioNote') }}</p>
        <ShownList whole skip no-search :items="state.scenes" :label="t('scene.scenes')" :text="(s) => s.name">
          <SceneList :state="state" list @error="report" />
        </ShownList>
      </section>

      <!-- In studio mode everything here edits the preview scene; otherwise the scene on air. -->
      <section v-if="current" class="stack pane" aria-labelledby="scene-items">
        <div class="items-head">
          <h2 id="scene-items">{{ t('scene.items', { scene: current.name }) }}</h2>
          <span class="stag" :class="editingPreview ? 'preview' : 'live'">{{ t(editingPreview ? 'scene.preview' : 'scene.onAir') }}</span>
          <div class="add">
            <Button
              :label="t('scene.addOverlay')"
              icon="pi pi-plus"
              size="small"
              text
              :disabled="!obsSources?.local || !addable.length || adding"
              aria-haspopup="true"
              aria-controls="add-overlay"
              @click="addMenu?.toggle($event)"
            />
            <Menu id="add-overlay" ref="addMenu" :model="addable" popup />
            <span v-if="obsSources && !obsSources.local" class="muted">{{ t('obsSources.notLocal') }}</span>
          </div>
        </div>
        <div class="items-scroll">
        <p v-if="!current.items.length">{{ t('scene.noItems') }}</p>
        <!-- One row per item; its name opens an editor row under it (one at a time), whose tabs group what can be
             changed. Field changes update in place, so the next click lands where it was aimed. -->
        <ShownList v-else whole skip no-search :items="rows" :label="t('scene.item')" :text="(i) => i.source">
        <table class="table source-list">
          <caption>{{ t('scene.order') }}</caption>
          <thead>
            <tr>
              <th scope="col" class="grip"><span class="sr-only">{{ t('scene.dragHint') }}</span></th>
              <th scope="col">{{ t('scene.item') }}</th>
              <th scope="col">{{ t('scene.kind') }}</th>
              <th scope="col" class="geo-head">{{ t('scene.position') }}</th>
              <th scope="col">{{ t('scene.shown') }}</th>
              <th scope="col">{{ t('scene.locked') }}</th>
              <th scope="col">{{ t('scene.move') }}</th>
            </tr>
          </thead>
          <tbody>
            <template v-for="item in rows" :key="`${item.id}:${resets}`">
              <tr
                :class="{
                  open: open === item.id,
                  group: item.kind === 'group',
                  moved: moved === item.id,
                  dragging: dragged === item.id,
                  [`drop-${dropSide}`]: over === item.id,
                  child: !!item.group,
                  faded: item.groupHidden,
                }"
                :data-item="item.id"
                draggable="true"
                @dragstart="onDragstart($event, item)"
                @dragover="onDragover($event, item)"
                @dragleave="over = null"
                @drop="onDrop($event, item)"
                @dragend="dragged = over = null"
              >
                <!-- Mouse dragging only; the arrow buttons and the menu move it from the keyboard. -->
                <td class="grip" aria-hidden="true"><i class="pi pi-bars"></i></td>
                <th scope="row">
                  <!-- A group folds its items away; they are numbered under it (9.1) and fade while it is hidden. -->
                  <span class="num">{{ item.num }}</span>
                  <Button
                    v-if="item.kind === 'group'"
                    :icon="folded.has(item.source) ? 'pi pi-chevron-right' : 'pi pi-chevron-down'"
                    text
                    rounded
                    size="small"
                    class="fold"
                    :aria-expanded="!folded.has(item.source)"
                    :aria-label="t('scene.foldGroup', { group: item.source })"
                    @click="toggleFold(item.source)"
                  />
                  <button
                    :ref="nameButtons.keep(item.id)"
                    type="button"
                    class="item-name"
                    :title="item.source"
                    :aria-expanded="open === item.id"
                    :aria-controls="`editor-${item.id}`"
                    @click="open = open === item.id ? null : item.id"
                  >
                    <i class="pi pi-angle-right" aria-hidden="true"></i><i :class="kindIcon(item.kind)" class="kind" aria-hidden="true"></i><span class="source">{{ item.source }}</span>
                  </button>
                  <RouterLink v-if="duplicates.has(item.source)" to="/obs-sources" class="dup">{{ t('scene.duplicate') }}</RouterLink>
                </th>
                <td class="kind-cell">{{ kindText(item.kind) }}</td>
                <td class="geo">{{ geoText(item) }}</td>
                <td>
                  <ToggleSwitch
                    :model-value="item.enabled"
                    :disabled="busy.has(item.id)"
                    :aria-label="t('scene.showItem', { item: item.source })"
                    @update:model-value="(v: boolean) => change(item, { enabled: v })"
                  />
                </td>
                <td>
                  <Button
                    :icon="item.locked ? 'pi pi-lock' : 'pi pi-lock-open'"
                    text
                    rounded
                    :class="{ locked: item.locked }"
                    :disabled="busy.has(item.id)"
                    :aria-pressed="item.locked"
                    :aria-label="t('scene.lockItem', { item: item.source })"
                    @click="change(item, { locked: !item.locked })"
                  />
                </td>
                <td class="move">
                  <Button
                    icon="pi pi-arrow-up"
                    text
                    rounded
                    :disabled="sib(item).at === 0 || busy.has(item.id)"
                    :aria-label="t('scene.forward', { item: item.source })"
                    @click="move(item, sib(item).at - 1)"
                  />
                  <Button
                    icon="pi pi-arrow-down"
                    text
                    rounded
                    :disabled="sib(item).at === sib(item).count - 1 || busy.has(item.id)"
                    :aria-label="t('scene.backward', { item: item.source })"
                    @click="move(item, sib(item).at + 1)"
                  />
                  <Button
                    icon="pi pi-ellipsis-v"
                    text
                    rounded
                    :disabled="busy.has(item.id)"
                    :aria-label="t('scene.moreMoves', { item: item.source })"
                    aria-haspopup="true"
                    aria-controls="move-menu"
                    @click="openMoveMenu($event, item, sib(item).at)"
                  />
                </td>
              </tr>
              <tr v-if="open === item.id" :id="`editor-${item.id}`" class="editor">
                <td colspan="7">
                  <SceneItemEditor
                    :ref="editors.keep(item.id)"
                    :item="item"
                    :editor="editor"
                    :busy="busy.has(item.id)"
                    :siblings="siblings(item)"
                    :local="obsSources?.local"
                    :move="(to: number) => move(item, to)"
                    @change="(what: ItemChange) => change(item, what)"
                    @move-below="(other: ItemRow) => moveBelow(item, other)"
                  />
                </td>
              </tr>
            </template>
          </tbody>
        </table>
        </ShownList>
        <Menu id="move-menu" ref="moveMenu" :model="moveItems" popup />
        </div>
      </section>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Menu from 'openvue/menu'
import type { MenuItem } from 'openvue/menuitem'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRowRefs } from './rowRefs'
import { errorMessage } from '../i18n'
import { ApiError } from './api'
import FullPage from './FullPage.vue'
import ShownList from './ShownList.vue'
import { errorToast } from './toasts'
import { servicesDown } from './status'
import { useLiveEvents } from './liveState'
import { addOverlay, overlayName, overlayRows, useObsSources, sizeText } from './obsSources'
import SceneItemEditor from './SceneItemEditor.vue'
import { type ItemChange, useItemEditor } from './sceneItemEditor'
import SceneList from './SceneList.vue'
import { type ItemRow, itemRows, kindIcon, kindKey, obsReady, setStudioMode, transitionNow, updateItem } from './scenes'
import { EMPTY } from './units'
import { keepFocusWhile } from './page'
import { useSwitchValues } from './switchValues'

const { t } = useI18n()
const toast = useToast()
const live = useLiveEvents()
const state = computed(() => live.value.obsState)
// The scene this page edits: the preview in studio mode, else the one on air.
const editingPreview = computed(() => !!state.value?.studioMode && !!state.value.preview)
const target = computed(() => (editingPreview.value ? state.value?.preview : state.value?.scene) ?? undefined)
const current = computed(() => state.value?.scenes.find((s) => s.name === target.value))
// The list's rows: the scene's items, each group's under it unless folded (this window only).
const folded = ref(new Set<string>())
function toggleFold(group: string) {
  const next = new Set(folded.value)
  if (!next.delete(group)) next.add(group)
  folded.value = next
}
const rows = computed(() => (current.value && target.value ? itemRows(target.value, current.value.items, folded.value) : []))
// Order counts among an item's own scene or group: items move inside it, never across.
const siblings = (item: ItemRow) => rows.value.filter((r) => r.scene === item.scene)
const sib = (item: ItemRow) => {
  const s = siblings(item)
  return { at: s.findIndex((r) => r.id === item.id), count: s.length }
}
// Items with a command in flight; their switches wait for it.
const busy = ref(new Set<number>())
// A switch shows the change it asked for until OBS reports it; a refused one is rebuilt from OBS's state.
const resets = ref(0)

const kindText = (kind: string) => {
  const key = kindKey(kind)
  return key ? t(key) : kind || EMPTY
}
const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))

// Sources showing an overlay that has another source too; read again as OBS's scenes and items change.
const obsSources = useObsSources()
watch(() => JSON.stringify([state.value?.scene, state.value?.scenes]), () => void useObsSources(true))
const duplicates = computed(
  () =>
    new Set(
      overlayRows(obsSources.value?.sources ?? [])
        .filter((r) => r.sources.length > 1)
        .flatMap((r) => r.sources.map((s) => s.name)),
    ),
)

// Studio mode: the transition picked here, starting from the one in use in OBS.
const transition = ref<string | null>(null)
watch(
  () => state.value?.transition,
  (now) => (transition.value = now ?? null),
  { immediate: true },
)
const studioBusy = ref(false)
keepFocusWhile(() => busy.value.size)
keepFocusWhile(() => studioBusy.value)
async function studio(command: () => Promise<unknown>) {
  studioBusy.value = true
  try {
    await command()
  } catch (e) {
    report(e)
  } finally {
    studioBusy.value = false
  }
}

const switches = useSwitchValues()
/** OBS says what it is now by itself; only a refused click has to be taken back. */
const switchStudio = (on: boolean) =>
  studio(() =>
    setStudioMode(on).catch(async (e) => {
      await switches.click('studio', on, async () => {})
      throw e
    }),
  )

// 加入 Overlay: the built-in overlays not in this scene yet, with their suggested size.
const addMenu = ref<InstanceType<typeof Menu>>()
const adding = ref(false)
const addable = computed<MenuItem[]>(() => {
  const scene = target.value
  if (!scene) return []
  return overlayRows(obsSources.value?.sources ?? [])
    .filter((r) => r.url && !r.scenes.includes(scene))
    .map((r) => ({
      label: t('scene.overlayOption', { name: overlayName(r, t), size: sizeText(r.entry.size, t) }),
      command: async () => {
        adding.value = true
        try {
          await addOverlay(scene, r, t)
        } catch (e) {
          report(e)
        } finally {
          adding.value = false
          void useObsSources(true)
        }
      },
    }))
})

// Order: OBS counts from the bottom, the admin API front to back from 0 (P2-12); `move` takes that index. The moved
// row flashes and keeps the keyboard once OBS reports the new order.
const moved = ref<number | null>(null)
let movedTimer: ReturnType<typeof setTimeout> | undefined
async function move(item: ItemRow, to: number) {
  const items = siblings(item)
  const target = Math.max(0, Math.min(items.length - 1, to))
  if (items.findIndex((o) => o.id === item.id) === target) return
  if (!(await change(item, { position: target }))) return
  moved.value = item.id
  clearTimeout(movedTimer)
  movedTimer = setTimeout(() => (moved.value = null), 1600)
  // OBS reports the new order after its answer: until then the number typed stays shown, as a switch does.
  const settled = () => sib(item).at === target || moved.value !== item.id
  if (settled()) return
  await new Promise<void>((done) => {
    const stop = watch(settled, () => {
      stop()
      done()
    })
  })
}
const nameButtons = useRowRefs<HTMLElement>()
const editors = useRowRefs<{ focusBelow: () => void }>()
watch(current, () => {
  if (moved.value === null) return
  const id = moved.value
  void nextTick(() => nameButtons.get(id)?.focus())
})
const moveBelow = (item: ItemRow, other: ItemRow) => {
  const items = siblings(item)
  const from = items.findIndex((o) => o.id === item.id)
  const at = items.findIndex((o) => o.id === other.id)
  return move(item, from < at ? at : at + 1)
}

// The row menu: to the front or the back, or right below another item (opens the editor at that field).
const moveMenu = ref<InstanceType<typeof Menu>>()
const moveItems = ref<MenuItem[]>([])
function openMoveMenu(e: Event, item: ItemRow, i: number) {
  const last = siblings(item).length - 1
  moveItems.value = [
    { label: t('scene.toFront'), icon: 'pi pi-angle-double-up', disabled: i === 0, command: () => move(item, 0) },
    { label: t('scene.toBack'), icon: 'pi pi-angle-double-down', disabled: i === last, command: () => move(item, last) },
    {
      label: t('scene.belowMenu'),
      icon: 'pi pi-arrow-down-right',
      command: () => {
        open.value = item.id
        editorTab.value = 'layout'
        void nextTick(() => editors.get(item.id)?.focusBelow())
      },
    },
  ]
  moveMenu.value?.toggle(e)
}

// Drag a row by anywhere on it; a line shows where it lands.
const dragged = ref<number | null>(null)
const over = ref<number | null>(null)
const dropSide = ref<'before' | 'after'>('before')
function onDragstart(e: DragEvent, item: ItemRow) {
  dragged.value = item.id
  e.dataTransfer?.setData('text/plain', String(item.id))
  if (e.dataTransfer) e.dataTransfer.effectAllowed = 'move'
}
function onDragover(e: DragEvent, item: ItemRow) {
  if (dragged.value === null || dragged.value === item.id) return
  // Only among the same scene's or group's items.
  if (rows.value.find((r) => r.id === dragged.value)?.scene !== item.scene) return
  e.preventDefault()
  const box = (e.currentTarget as HTMLElement).getBoundingClientRect()
  dropSide.value = e.clientY < box.top + box.height / 2 ? 'before' : 'after'
  over.value = item.id
}
function onDrop(e: DragEvent, target: ItemRow) {
  const from = rows.value.find((o) => o.id === dragged.value)
  dragged.value = over.value = null
  if (!from || from.id === target.id || from.scene !== target.scene) return
  e.preventDefault()
  const items = siblings(from)
  const fromAt = items.indexOf(from)
  let at = items.indexOf(target) + (dropSide.value === 'after' ? 1 : 0)
  if (fromAt < at) at--
  void move(from, at)
}

// The open item's editor; its state lives as long as the page, not the editor row.
const editor = useItemEditor({ state, target, current, rows, siblings, change, report })
const { open, editorTab, placements, transforms, rel } = editor
// The relative alignment's choice, which the page's tests set directly.
defineExpose({ rel })

const geoText = (item: ItemRow) => {
  const p = placements.value.get(item.id)
  if (!p) return EMPTY
  const at = `${Math.round(p.x)}, ${Math.round(p.y)}`
  const tr = transforms.value.get(item.id)
  const turned = tr?.rotation ? ` · ${tr.rotation}°` : ''
  const flipped = tr && (tr.flip_h || tr.flip_v) ? ` · ${t('scene.flipped')}` : ''
  return (p.width ? `${at} · ${Math.round(p.width)} × ${Math.round(p.height)}` : at) + turned + flipped
}

async function change(item: ItemRow, what: ItemChange) {
  const scene = item.scene
  if (!scene) return false
  busy.value = new Set(busy.value).add(item.id)
  try {
    await updateItem(scene, item.obsId, what)
    return true
  } catch (e) {
    resets.value++
    report(e)
    return false
  } finally {
    const next = new Set(busy.value)
    next.delete(item.id)
    busy.value = next
  }
}
</script>

<style scoped>
/* A large editor takes the window's whole width, not the 72rem of the other pages. */
main.scenes-page {
  max-width: 120rem;
}

/* Wide and tall enough: the page fits the window and each pane scrolls; the table head stays. In a window too short for
   that (canPinTop, also a large text size) --page-head-h is 0 and the title scrolls away first. */
@media (min-height: 560px) {
  @container view (min-width: 48.0625rem) {
    .scene-panes {
      display: grid;
      grid-template-columns: minmax(12rem, min(17rem, 30%)) minmax(0, 1fr);
      gap: 1rem;
      height: calc(100vh - var(--appbar-h, 0px) - var(--page-head-h, 0px) - var(--page-notes-h, 0px) - 3rem);
      /* Low enough that the shortest window that leaves room for the title fits with a notice showing. */
      min-height: 14rem;
    }

    .pane {
      display: flex;
      flex-direction: column;
      min-height: 0;
      overflow-y: auto;
    }

    /* Only the list and the table scroll, so each pane's heading stays. The pane itself scrolls only when what is
       above them (studio mode's bar) leaves them no room. */
    .pane:first-child :deep(.scene-list) {
      min-height: 2.75rem;
      overflow-y: auto;
    }

    /* The items lay out by their pane's width: beside the list it can be too narrow for the table. */
    .pane:last-child {
      container: view items-pane / inline-size;
    }
  }

  /* The pane is a container of its own, so these ask for it (it is one only beside the list), not for its width: in a
     narrow pane the names would else pin below the app bar, as on a page that scrolls, and cover the first row. */
  @container items-pane (min-width: 0) {
    /* Positioned, so the list end's sr-only mark scrolls with the rows instead of lengthening the page. */
    .items-scroll {
      position: relative;
      min-height: 0;
      overflow: auto;
    }

    .items-scroll thead th {
      position: sticky;
      top: 0;
      z-index: 1;
      background: var(--p-surface-900);
    }
  }
}

/* One column (narrow, or too short for the two panes above): the scenes go in a grid, as many across as fit, and keep
   to exactly three rows (SceneList.vue's row size), so the items are near. While more rows are below, the last one
   fades out. The same rules twice: a container query and a media query cannot share one block. */
@container view (max-width: 48rem) {
  .pane:first-child :deep(.scene-list) {
    grid-template-columns: repeat(auto-fill, minmax(min(15rem, 100%), 1fr));
    max-height: calc(3 * var(--sc-row) + 2 * var(--sc-gap));
    overflow-y: auto;
  }

  .pane:first-child :deep(.scene-list.more) {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 1.5rem), transparent);
  }
}

@media (max-height: 559.98px) {
  .pane:first-child :deep(.scene-list) {
    grid-template-columns: repeat(auto-fill, minmax(min(15rem, 100%), 1fr));
    max-height: calc(3 * var(--sc-row) + 2 * var(--sc-gap));
    overflow-y: auto;
  }

  .pane:first-child :deep(.scene-list.more) {
    mask-image: linear-gradient(to bottom, #000 calc(100% - 1.5rem), transparent);
  }
}

/* Each side is a card, as the prototype. */
.pane {
  padding: 1rem 1.125rem;
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.pane h2 {
  margin: 0;
}

.grip {
  width: 1.5rem;
  padding-inline: 0.25rem;
  color: var(--p-text-muted-color);
  cursor: grab;
}

.item-name .kind {
  margin-inline: 0.125rem 0.375rem;
  color: var(--p-text-muted-color);
}

.locked {
  color: var(--p-primary-color);
}

.items-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.75rem;
}

.items-head h2 {
  margin: 0;
}

.stag {
  padding: 0 0.5rem;
  border-radius: 999px;
  font-size: 0.75rem;
}

.stag.live {
  background: color-mix(in srgb, var(--p-red-400) 20%, transparent);
  color: var(--p-red-300);
}

.stag.preview {
  background: color-mix(in srgb, var(--p-green-400) 20%, transparent);
  color: var(--p-green-300);
}

.table {
  width: 100%;
  max-width: 60rem;
}

.item-name {
  display: inline-flex;
  align-items: center;
  gap: 0.375rem;
  padding: 0.125rem 0.25rem;
  border: 0;
  border-radius: 4px;
  background: none;
  color: inherit;
  font: inherit;
  text-align: start;
  cursor: pointer;
}

/* A long source name ends in an ellipsis (its title has the whole of it) instead of widening the table. */
.item-name .source {
  display: inline-block;
  min-width: 0;
  max-width: 11rem;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.item-name:hover {
  background: var(--p-surface-800);
}

.item-name .pi {
  font-size: 0.75rem;
  color: var(--p-text-muted-color);
  transition: transform 0.15s;
}

.item-name[aria-expanded='true'] .pi {
  transform: rotate(90deg);
}

tr.open > *,
tr.editor > td {
  background: var(--p-surface-900);
}

tbody tr[draggable='true'] {
  cursor: grab;
}

tr.dragging {
  opacity: 0.4;
}

tr.drop-before > * {
  box-shadow: inset 0 2px 0 var(--p-primary-color);
}

tr.drop-after > * {
  box-shadow: inset 0 -2px 0 var(--p-primary-color);
}

tr.moved > * {
  animation: moved 1.6s ease-out;
}

@keyframes moved {
  from {
    background: color-mix(in srgb, var(--p-primary-color) 25%, transparent);
  }
}

@media (prefers-reduced-motion: reduce) {
  tr.moved > * {
    animation: none;
    outline: 1px solid var(--p-primary-color);
  }
}

.geo {
  font-variant-numeric: tabular-nums;
  color: var(--p-text-muted-color);
}

caption {
  text-align: start;
  color: var(--p-text-muted-color);
  padding-bottom: 0.25rem;
  white-space: nowrap;
}

/* Short cells keep to one line (a number and its name, the kind, the position); a narrow pane scrolls the table
   sideways rather than breaking them a character a line. */
tbody th,
.kind-cell,
.geo {
  white-space: nowrap;
}

/* The scene list and the items table fill their card's width (the card is a .stack, which keeps children to their
   own width). */
.pane > :deep(.scene-list),
.pane > .items-scroll {
  align-self: stretch;
}

tbody th {
  font-weight: normal;
}

/* Numbers from the front; a group's items are indented under it and fade while it is hidden. */
.num {
  display: inline-block;
  min-width: 2rem;
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
  font-size: 0.8125rem;
}

.fold {
  margin-right: 0.125rem;
}

tr.child > th {
  padding-left: 2rem;
}

tr.faded > * {
  opacity: 0.55;
}

.dup {
  position: relative;
  margin-inline-start: 0.5rem;
  padding: 0 0.375rem;
  border: 1px solid var(--p-yellow-700);
  border-radius: 999px;
  color: var(--p-yellow-200);
  font-size: 0.75rem;
  font-weight: 400;
  text-decoration: none;
}

/* At least 24px to press (WCAG 2.5.8), whatever the pill's own size. */
.dup::after {
  content: '';
  position: absolute;
  inset: min(0px, 50% - 12px);
}

.move {
  white-space: nowrap;
}

/* Too wide for every column, too wide for the two-line rows: the position goes (it is in the item's editor). */
@container view (min-width: 45.0625rem) and (max-width: 58rem) {
  .geo,
  .geo-head {
    display: none;
  }
}

/* A narrow page: each item is two lines. Grip, name, show, lock and more on the first; kind, position and the move
   arrows under the name. The number goes, the row's place shows it. */
@container view (max-width: 45rem) {
  /* Tight gaps and edges: the name gets the room left by the grip, the switches and more. */
  tbody tr[data-item] {
    gap: 0.125rem 0.25rem;
    padding: 0.5rem 0.25rem;
  }

  tbody tr[data-item] > .grip {
    flex-basis: auto;
    order: 1;
  }

  /* The name keeps to one line and ends in an ellipsis; the button still reads the whole name. */
  tbody tr[data-item] > th {
    display: flex;
    flex: 1 1 0;
    align-items: center;
    order: 2;
    min-width: 0;
  }

  .item-name {
    min-width: 0;
  }

  .item-name .source {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  tbody tr[data-item] > td {
    order: 3;
  }

  /* More stays on the first line; the arrows go to the second. */
  tbody tr[data-item] > .move {
    display: contents;
  }

  .move > * {
    order: 6;
  }

  .move > :last-child {
    order: 3;
  }

  /* The line break. */
  tbody tr[data-item]::after {
    content: '';
    flex-basis: 100%;
    order: 4;
  }

  tbody tr[data-item] > .kind-cell {
    order: 5;
    margin-left: 2rem;
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
  }

  tbody tr[data-item] > .geo {
    order: 5;
    margin-left: auto;
    font-size: 0.75rem;
  }

  .num {
    display: none;
  }

  tr.child[data-item] {
    padding-left: 2rem;
  }

  tr.child > th {
    padding-left: 0;
  }

  /* Shade the whole row, not each cell. */
  tr.group[data-item] {
    background: color-mix(in srgb, var(--p-surface-800) 45%, transparent);
  }

  tr.open[data-item] {
    background: var(--p-surface-800);
  }

  tr.open[data-item] > * {
    background: none;
  }
}

.add {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1rem;
  align-items: center;
  margin-left: auto;
}

.muted {
  color: var(--p-text-muted-color);
}

.studio-bar {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  grid-template-areas:
    'prev live'
    'pick take';
  gap: 0.5rem;
  align-items: center;
}

.slot {
  display: grid;
  min-width: 0;
  padding: 0.375rem 0.625rem;
  border: 2px solid;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.slot small {
  font-size: 0.6875rem;
  font-weight: 700;
}

.slot b {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}

.slot.preview {
  grid-area: prev;
  border-color: var(--p-green-400);
}

.slot.live {
  grid-area: live;
  border-color: var(--p-red-400);
}

.slot.preview small {
  color: var(--p-green-400);
}

.slot.live small {
  color: var(--p-red-400);
}

.pick {
  grid-area: pick;
  min-width: 0;
}

.take {
  grid-area: take;
}

.switch {
  display: inline-flex;
  gap: 0.5rem;
  align-items: center;
}
</style>
