<template>
  <!-- 字幕: live captions of what the streamer says, on screen. Drawn ahead of its backend (dev mode only). -->
  <FullPage :intro="t('captions.summary')" overlay="captions">
    <FormPanel fit>
      <FormRow :label="t('captions.on')" label-id="cap-on" end>
        <ToggleSwitch v-model="on" aria-labelledby="cap-on" :pt="{ input: { 'aria-describedby': 'cap-on-hint' } }" />
        <template #hint><span id="cap-on-hint">{{ t('captions.onHint') }}</span></template>
      </FormRow>
      <FormRow :label="t('captions.mic')" input-id="cap-mic">
        <Select input-id="cap-mic" :aria-label="t('captions.mic')" :model-value="preview?.mic" :options="preview ? [preview.mic] : []" :placeholder="t('captions.noMic')" />
      </FormRow>
      <FormRow :label="t('captions.language')" input-id="cap-language">
        <Select v-model="language" input-id="cap-language" :aria-label="t('captions.language')" :options="LANGUAGES" />
      </FormRow>
      <FormRow :label="t('captions.offWhenSinging')" label-id="cap-singing" end>
        <ToggleSwitch v-model="offWhenSinging" aria-labelledby="cap-singing" />
      </FormRow>
    </FormPanel>
  </FullPage>
</template>

<script setup lang="ts">
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'

const LANGUAGES = ['中文（台灣）', 'English', '日本語']

const { t } = useI18n()
const language = ref(LANGUAGES[0])
const offWhenSinging = ref(true)
const on = ref(false)
const preview = shallowRef<typeof import('../../../src/admin/preview/chat')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('../../../src/admin/preview/chat').then((m) => (preview.value = m))
</script>
