<template>
  <!-- 顯示: how chat lines look in the admin UI (saved, shared by every chat view). -->
  <div ref="root" class="display-menu" :class="{ compact: iconOnly, floating: popover && !iconOnly }">
    <Button
      ref="trigger"
      :label="iconOnly ? undefined : t('chat.display.title')"
      :aria-label="iconOnly ? t('chat.display.dockTitle') : undefined"
      icon="pi pi-sliders-h"
      :size="iconOnly || popover ? undefined : 'small'"
      :text="iconOnly"
      :rounded="iconOnly"
      :severity="!iconOnly ? 'secondary' : undefined"
      :aria-expanded="open"
      :aria-controls="id"
      @click="open = !open"
    />
    <!-- Top to bottom, each label over its control (as the prototype): side, style, what shows, text size. -->
    <div v-if="open" :id="id" class="panel" role="group" :aria-label="t('chat.display.title')">
      <!-- Only in the docked panel: which side of the pages it sits on (wide windows). -->
      <div v-if="dockSide" class="group">
        <span :id="`${id}-side`" class="group-label">{{ t('chat.display.side') }}</span>
        <SelectButton
          :model-value="dock.side"
          :options="SIDES"
          :option-label="(s: Side) => t(`chat.display.sides.${s}`)"
          :allow-empty="false"
          :aria-labelledby="`${id}-side`"
          @update:model-value="setSide"
        />
      </div>
      <div class="group">
        <span :id="`${id}-style`" class="group-label">{{ t('chat.display.style') }}</span>
        <SelectButton
          :model-value="chatDisplay.style"
          :options="STYLES"
          :option-label="(s: Style) => t(`chat.display.styles.${s}`)"
          :allow-empty="false"
          :aria-labelledby="`${id}-style`"
          @update:model-value="(style: Style) => save({ style })"
        />
      </div>
      <div class="checks">
        <!-- 事件 only in the docked panel, the one chat view that lists alerts. -->
        <span v-for="k in dockSide ? [...TOGGLES, 'events' as const] : TOGGLES" :key="k" class="check">
          <Checkbox :model-value="chatDisplay[k] !== false" :input-id="`${id}-${k}`" binary @update:model-value="(v: boolean) => save({ [k]: v })" />
          <label :for="`${id}-${k}`">{{ t(`chat.display.${k}`) }}</label>
        </span>
        <!-- A view's own switches, with the shared ones. -->
        <slot name="checks" />
      </div>
      <div class="group">
        <label :for="`${id}-size`" class="group-label">{{ t('chat.display.textSize') }}</label>
        <span class="slider">
          <input
            :id="`${id}-size`"
            type="range"
            :min="TEXT_SIZE_RANGE.min"
            :max="TEXT_SIZE_RANGE.max"
            :step="TEXT_SIZE_RANGE.step"
            :value="chatDisplay.textSize"
            :aria-valuetext="`${chatDisplay.textSize}%`"
            @change="save({ textSize: Number(($event.target as HTMLInputElement).value) })"
          />
          <output :for="`${id}-size`">{{ chatDisplay.textSize }}%</output>
        </span>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import SelectButton from 'openvue/selectbutton'
import { useToast } from 'openvue/usetoast'
import { nextTick, onBeforeUnmount, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas } from '../../../src/admin/api'
import { type ChatDisplay, TEXT_SIZE_RANGE, chatDisplay, saveChatDisplay } from '../../../src/admin/chatDisplay'
import { setSide as saveSide, useDock } from '../../../src/admin/dock'
import { errorToast } from '../../../src/admin/toasts'

type Style = ChatDisplay['style']
type Side = Schemas['DockSide']
const SIDES: Side[] = ['left', 'right']
defineProps<{ dockSide?: boolean; iconOnly?: boolean; popover?: boolean }>()
const STYLES: Style[] = ['compact', 'standard', 'comfortable']
const TOGGLES = ['avatars', 'badges', 'time'] as const

const { t } = useI18n()
const toast = useToast()
const id = useId()
const open = ref(false)
const root = ref<HTMLElement>()
const trigger = ref<{ $el: HTMLElement }>()

function onKeydown(e: KeyboardEvent) {
  if (e.key !== 'Escape' || !open.value) return
  e.preventDefault()
  e.stopPropagation()
  open.value = false
  void nextTick(() => trigger.value?.$el.focus())
}

function onPointerdown(e: PointerEvent) {
  const target = e.target as Node | null
  if (!open.value || !target || root.value?.contains(target)) return
  open.value = false
}

watch(open, (isOpen) => {
  if (isOpen) {
    document.addEventListener('keydown', onKeydown, true)
    document.addEventListener('pointerdown', onPointerdown)
  } else {
    document.removeEventListener('keydown', onKeydown, true)
    document.removeEventListener('pointerdown', onPointerdown)
  }
})

onBeforeUnmount(() => {
  document.removeEventListener('keydown', onKeydown, true)
  document.removeEventListener('pointerdown', onPointerdown)
})

const dock = useDock()
async function setSide(side: Side) {
  try {
    await saveSide(side)
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}

async function save(change: Partial<ChatDisplay>) {
  try {
    await saveChatDisplay(change)
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}
</script>

<style scoped>
.display-menu {
  display: grid;
  gap: 0.5rem;
}

.display-menu.compact {
  display: inline-flex;
}

.display-menu.floating {
  position: relative;
  display: inline-flex;
}

.display-menu.compact .panel,
.display-menu.floating .panel {
  position: absolute;
  top: calc(100% + 0.25rem);
  right: 0.5rem;
  z-index: 10;
  background: var(--p-surface-900);
  box-shadow: 0 0.5rem 1.5rem rgb(0 0 0 / calc(0.5 * var(--tk-shadow-scale, 1)));
}

.display-menu.compact .panel {
  left: 0.5rem;
}

.display-menu.floating .panel {
  right: 0;
  width: min(22rem, 90vw);
}

/* Narrow toolbar: anchor full-width to the toolbar instead of overhanging past the left edge. */
@container view (max-width: 45rem) {
  .display-menu.floating {
    position: static;
  }

  .display-menu.floating .panel {
    left: 0.5rem;
    right: 0.5rem;
    width: auto;
  }
}

.panel {
  display: grid;
  justify-items: start;
  gap: 0.75rem;
  padding: 0.75rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 6px;
}

/* A label right over its control, so a narrow panel never parts them. */
.group {
  display: grid;
  justify-items: start;
  gap: 0.25rem;
}

.group-label {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

/* 頭像, 徽章, 時間 (and 事件 in the dock) side by side. */
.checks {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem 0.625rem;
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  font-size: 0.875rem;
}
.slider {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.slider input {
  accent-color: var(--p-primary-color);
}

.slider output {
  min-width: 3rem;
  font-variant-numeric: tabular-nums;
}
</style>
