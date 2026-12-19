<template>
  <!-- 顯示秒數 of one alert kind; applied at once. -->
  <Select
    v-model="field.value.value"
    :options="options"
    option-label="label"
    option-value="value"
    option-disabled="disabled"
    :aria-label="t('alerts.seconds.of', { kind: label })"
    @update:model-value="field.commit()"
  />
</template>

<script setup lang="ts">
import Select from 'openvue/select'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from './api'
import { useDrawerSetting } from './drawer'
import limits from '../api/limits.json'

const props = defineProps<{ kind: string; label: string; saved: Schemas['AlertSeconds']; silent: boolean }>()
const { t } = useI18n()

// As long as the sound; the API's `null`, which Select shows as nothing chosen.
const SOUND = 'sound'
const field = useDrawerSetting(ref<number | typeof SOUND>(props.saved.seconds ?? SOUND), (v) =>
  api(client.PUT('/api/admin/alerts/seconds/{kind}', { params: { path: { kind: props.kind } }, body: { seconds: v === SOUND ? null : v } })),
)

const options = computed(() => [
  { value: SOUND, label: t('alerts.seconds.sound'), disabled: props.silent },
  ...limits.alerts.seconds.map((n) => ({ value: n, label: t('alerts.seconds.n', { n }), disabled: false })),
])

// A muted kind has no sound to last as long as: it goes back to its default.
watch(
  () => props.silent,
  (silent) => {
    if (!silent || field.value.value !== SOUND) return
    field.value.value = props.saved.default_seconds
    void field.commit()
  },
  { immediate: true },
)
</script>
