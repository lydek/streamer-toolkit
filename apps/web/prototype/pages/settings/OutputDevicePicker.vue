<template>
  <!-- A row of a FormPanel. -->
  <FormRow :label="t('outputDevice.label')" input-id="preview-output">
    <div class="row">
      <Select
        :model-value="outputDevice?.id ?? DEFAULT"
        input-id="preview-output"
        :aria-label="t('outputDevice.label')"
        :pt="{ label: { 'aria-describedby': 'preview-output-hint' } }"
        :options="options"
        option-label="label"
        option-value="id"
        @update:model-value="pick"
      />
      <Button v-if="!named" :label="t('outputDevice.names')" text size="small" @click="load(true)" />
    </div>
    <template #hint><span id="preview-output-hint">{{ t('settings.audioHint') }}</span></template>
  </FormRow>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Select from 'openvue/select'
import { computed, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FormRow from '../../../src/admin/FormRow.vue'
import { type OutputDevice, chooseOutput, listOutputs, outputDevice } from '../../../src/admin/outputDevice'

const { t } = useI18n()
const devices = shallowRef<OutputDevice[]>([])
// Until the one-time microphone question, devices show as #1, #2… or not at all.
const named = ref(true)
// Not '': the Select takes an empty string as no choice and shows nothing. Device lists never hold this ID.
const DEFAULT = 'default'
// shortcut: the browser lists the output devices, not the Host, so the contract cannot fake any: the old prototype's two
// demo devices are added here; strip them (and `outputDevice.demo*` in zh-TW.json) when the page moves back to the app.
const DEMO = [{ id: 'demo-headset', label: t('outputDevice.demoHeadset') }, { id: 'demo-speakers', label: t('outputDevice.demoSpeakers') }]
const options = computed(() => {
  const list = [{ id: DEFAULT, label: t('outputDevice.default') }, ...DEMO, ...devices.value]
  // The saved device stays listed while it is unplugged, so the choice still shows (the default plays meanwhile).
  const saved = outputDevice.value
  if (saved && !list.some((d) => d.id === saved.id)) list.push({ id: saved.id, label: saved.label })
  return list
})

async function load(withNames = false) {
  ;({ devices: devices.value, named: named.value } = await listOutputs(withNames))
}

function pick(id: string) {
  chooseOutput(id !== DEFAULT ? options.value.find((d) => d.id === id) : undefined)
}

void load()
</script>

<style scoped>
.row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
}

.row :deep(.p-select) {
  width: 20rem;
  max-width: 100%;
}
</style>
