<template>
  <section v-show="shown" aria-labelledby="general">
    <h2 id="general" tabindex="-1">{{ t('settings.general') }}</h2>
    <p v-if="unreadable" role="alert">{{ t('settings.unreadable') }}</p>
    <!-- Dragging changes only the preview; letting go applies it to the window, so the page does not jump. -->
    <FormPanel :heading="t('settings.appearance')">
      <FormRow :label="t('settings.theme')" label-id="theme-label" top>
        <ThemePicker labelledby="theme-label" />
      </FormRow>
      <FormRow :label="t('settings.textSize')" input-id="text-size">
        <span class="slider">
          <input
            id="text-size"
            type="range"
            :min="TEXT_SIZE.min"
            :max="TEXT_SIZE.max"
            :step="TEXT_SIZE.step"
            :value="textDraft"
            aria-describedby="text-size-preview"
            @input="textDraft = Number(($event.target as HTMLInputElement).value)"
            @change="commitTextSize"
          />
          <output for="text-size">{{ textDraft }}%</output>
        </span>
        <p id="text-size-preview" class="preview" :style="{ fontSize: `${textDraft / textSize}rem` }">
          {{ t('settings.textSizePreview') }}
        </p>
      </FormRow>
      <!-- English comes later: listed, not choosable. -->
      <FormRow :label="t('settings.language')" input-id="language">
        <Select input-id="language" :aria-label="t('settings.language')" :model-value="'zh-TW'" :options="LANGUAGES" option-label="label" option-value="value" option-disabled="later" />
      </FormRow>
    </FormPanel>
    <p v-if="ask.value.value === undefined">{{ loadText }}</p>
    <!-- Each switch shows once its own setting has loaded, so one failing read does not hide the other. -->
    <FormPanel v-if="ask.value.value !== undefined || checkUpdates.value.value !== undefined">
      <FormRow v-if="ask.value.value !== undefined" :label="t('settings.askBeforeClose')" input-id="ask-before-close" end>
        <ToggleSwitch v-model="ask.value.value" input-id="ask-before-close" @update:model-value="ask.commit()" />
      </FormRow>
      <FormRow v-if="checkUpdates.value.value !== undefined" :label="t('update.check')" input-id="check-updates" end>
        <ToggleSwitch v-model="checkUpdates.value.value" input-id="check-updates" @update:model-value="checkUpdates.commit()" />
      </FormRow>
    </FormPanel>
    <FormPanel :heading="t('outputDevice.heading')">
      <OutputDevicePicker />
    </FormPanel>
  </section>
</template>

<script setup lang="ts">
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, api, client } from '../../../src/admin/api'
import { useDrawerSetting } from '../../../src/admin/drawer'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import { errorToast } from '../../../src/admin/toasts'
import OutputDevicePicker from '../../../src/admin/OutputDevicePicker.vue'
import { TEXT_SIZE, saveTextSize, useTextSize } from '../../../src/admin/textsize'
import ThemePicker from '../../../src/admin/ThemePicker.vue'

// Settings › general. The page (SettingsView.vue) runs `loads` with its other loads; whether this build can look for
// a new version comes with the update check's setting and goes to the about section (`canCheck`).
defineProps<{ shown: boolean; loadText: string }>()
const emit = defineEmits<{ canCheck: [boolean] }>()
const { t } = useI18n()
const toast = useToast()
const LANGUAGES = [
  { value: 'zh-TW', label: '繁體中文', later: false },
  { value: 'en', label: 'English（之後）', later: true },
]
const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))

const textSize = useTextSize()
const textDraft = ref(textSize.value)
watch(textSize, (n) => (textDraft.value = n))
async function commitTextSize() {
  try {
    await saveTextSize(textDraft.value)
  } catch (e) {
    textDraft.value = textSize.value
    report(e)
  }
}

// Saved values are undefined until loaded; their fields show only after that.
const askSaved = ref<boolean>()
const unreadable = ref(false)
const ask = useDrawerSetting(askSaved, (v) => api(client.PUT('/api/admin/general', { body: { ask_before_close: v! } })))

const checkSaved = ref<boolean>()
const checkUpdates = useDrawerSetting(checkSaved, (v) =>
  api(client.PUT('/api/admin/update/check', { body: { enabled: v! } })),
)

async function loadGeneral() {
  const before = askSaved.value
  const { ask_before_close, settings_unreadable } = await api(client.GET('/api/admin/general'))
  unreadable.value = settings_unreadable ?? false
  // A toggle saved while this read was in flight is newer than what it returned.
  if (askSaved.value === before) askSaved.value = ask_before_close
}

async function loadUpdateCheck() {
  const state = await api(client.GET('/api/admin/update'))
  checkSaved.value = state.check
  emit('canCheck', state.can_check)
}

// The close hint's "Don't show again" can change this while the page is open; the window is hidden then, so
// reading it again when the window is shown or focused again is enough.
const reloadGeneral = () => {
  if (document.visibilityState === 'visible') void loadGeneral().catch(() => {})
}

onMounted(() => {
  window.addEventListener('focus', reloadGeneral)
  document.addEventListener('visibilitychange', reloadGeneral)
})
onBeforeUnmount(() => {
  window.removeEventListener('focus', reloadGeneral)
  document.removeEventListener('visibilitychange', reloadGeneral)
})

defineExpose({
  /** The reads still missing (each loads once), in the page's load order. */
  loads: () => [askSaved.value === undefined && loadGeneral(), checkSaved.value === undefined && loadUpdateCheck()],
})
</script>

<style scoped>
.slider {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  max-width: 20rem;
}

.slider input {
  flex: 1;
  accent-color: var(--p-primary-color);
}

.preview {
  margin: 0.25rem 0 0;
  color: var(--p-text-muted-color);
}

/* Panels of one section, one under another. */
.form-panel + .form-panel,
p + .form-panel {
  margin-top: 1rem;
}
</style>
