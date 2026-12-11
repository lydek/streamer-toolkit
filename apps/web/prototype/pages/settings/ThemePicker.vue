<template>
  <!-- One card per theme, drawn in its own colors (prototype `.themes`). Native radios: the arrow keys move. -->
  <div class="themes" role="radiogroup" :aria-labelledby="labelledby">
    <label v-for="card in CARDS" :key="card.id" class="theme">
      <input type="radio" name="admin-theme" :value="card.id" :checked="themeChoice === card.id" @change="pick(card.id)" />
      <!-- `system` shows the page colors of the pair it follows. -->
      <span v-if="card.id === 'system'" class="sample split" aria-hidden="true">
        <span :style="{ background: THEMES.lavender.s950 }"></span><span :style="{ background: THEMES.daylight.s950 }"></span>
      </span>
      <span v-else class="sample" :style="{ background: card.colors.s950, color: card.colors.s0 }" aria-hidden="true">
        <span class="now" :style="{ color: card.colors.primary }">{{ t('settings.themeSample.now') }}</span>
        <span class="song">{{ t('settings.themeSample.song') }}</span>
        <span class="dots">
          <em v-for="hue in HUES" :key="hue" :style="{ background: card.colors[hue] }"></em>
        </span>
      </span>
      <span class="name">{{ t(`settings.themes.${card.id}`) }}<small>{{ t(`settings.themeScheme.${card.scheme}`) }}</small></span>
    </label>
  </div>
</template>

<script setup lang="ts">
import { useToast } from 'openvue/usetoast'
import { onMounted } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError } from '../../../src/admin/api'
import { type ThemeChoice, loadTheme, saveTheme, themeChoice } from '../../../src/admin/theme'
import { THEME_IDS, THEMES } from '../../../src/admin/themes'
import { errorToast } from '../../../src/admin/toasts'

defineProps<{ labelledby: string }>()
const { t } = useI18n()
const toast = useToast()

const HUES = ['green', 'yellow', 'blue', 'red'] as const
const CARDS = [
  ...THEME_IDS.map((id) => ({ id, colors: THEMES[id], scheme: THEMES[id].scheme })),
  { id: 'system' as const, colors: THEMES.lavender, scheme: 'system' },
]

async function pick(id: ThemeChoice) {
  try {
    await saveTheme(id)
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  }
}

// A read that failed at start is tried again here.
onMounted(() => void loadTheme())
</script>

<style scoped>
.themes {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(10rem, 100%), 1fr));
  gap: 0.75rem;
}

.theme {
  position: relative;
  display: grid;
  gap: 0.5rem;
  padding: 0.5rem;
  border: 2px solid var(--p-surface-800);
  border-radius: 6px;
  cursor: pointer;
}

.theme input {
  position: absolute;
  opacity: 0;
}

.theme:has(input:checked) {
  border-color: var(--p-primary-color);
}

.theme:has(input:focus-visible) {
  outline: 2px solid var(--p-primary-color);
  outline-offset: 2px;
}

.sample {
  display: grid;
  gap: 0.125rem;
  min-height: 4.25rem;
  padding: 0.625rem;
  border-radius: 4px;
  box-shadow: inset 0 0 0 1px var(--p-surface-700);
}

.sample.split {
  grid-template-columns: 1fr 1fr;
  gap: 0;
  padding: 0;
  overflow: hidden;
}

.now {
  font-size: 0.6875rem;
}

.song {
  font-size: 0.875rem;
  font-weight: 700;
}

.dots {
  display: flex;
  gap: 0.25rem;
  margin-top: 0.25rem;
}

.dots em {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
}

.name {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0 0.375rem;
  font-size: 0.875rem;
}

.name small {
  color: var(--p-text-muted-color);
  font-weight: 400;
}
</style>
