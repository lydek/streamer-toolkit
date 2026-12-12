<template>
  <!-- 字幕: live captions of what the streamer says, on screen. Drawn ahead of its backend (dev mode only). -->
  <FullPage :intro="t('captions.summary')">
    <FormPanel fit>
      <FormRow :label="t('captions.on')" label-id="cap-on" end>
        <ToggleSwitch disabled aria-labelledby="cap-on" :pt="{ input: { 'aria-describedby': 'cap-on-hint' } }" />
        <template #hint><span id="cap-on-hint">{{ t('captions.onHint') }}</span></template>
      </FormRow>
      <FormRow :label="t('captions.mic')" input-id="cap-mic">
        <Select input-id="cap-mic" :aria-label="t('captions.mic')" :model-value="preview?.mic" :options="preview ? [preview.mic] : []" :placeholder="t('captions.noMic')" disabled />
      </FormRow>
      <FormRow :label="t('captions.language')" input-id="cap-language">
        <Select v-model="language" input-id="cap-language" :aria-label="t('captions.language')" :options="LANGUAGES" />
      </FormRow>
      <FormRow :label="t('captions.offWhenSinging')" label-id="cap-singing" end>
        <ToggleSwitch disabled aria-labelledby="cap-singing" />
      </FormRow>
    </FormPanel>
  </FullPage>
</template>

<script setup lang="ts">
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'

const LANGUAGES = ['中文（台灣）', 'English', '日本語']

const { t } = useI18n()
const language = ref(LANGUAGES[0])
const preview = shallowRef<typeof import('./preview/chat')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/chat').then((m) => (preview.value = m))
</script>
