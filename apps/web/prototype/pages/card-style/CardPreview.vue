<template>
  <!-- The default card template with the content typed under 卡片樣式, drawn in TemplateCanvas's sandboxed frame. -->
  <section class="previews" :aria-label="t('cardStyle.preview')">
    <SelectButton v-model="sample" :options="SAMPLES" option-label="label" option-value="value" :allow-empty="false" :aria-label="t('cardStyle.previewMode')" />
    <div class="stage">
      <TemplateCanvas :state="look" :title="t('cardStyle.preview')" :replay="runs" />
      <PreviewReplay @click="runs++" />
    </div>
  </section>
</template>

<script setup lang="ts">
import SelectButton from 'openvue/selectbutton'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import PreviewReplay from '../../../src/admin/PreviewReplay.vue'
import { KINDS } from '../template-editor/model'
import { library, lookOf } from '../template-editor/store'
import TemplateCanvas from '../template-editor/TemplateCanvas.vue'

const { t } = useI18n()
const SAMPLES = KINDS.checkin.samples.map(([value, label]) => ({ value, label }))
const sample = ref('new')
const runs = ref(0)
const look = computed(() => ({ ...lookOf(library.defaults.checkin), sample: sample.value, fill: true }))
watch(sample, () => runs.value++)
</script>

<style scoped>
.previews {
  display: grid;
  gap: 0.75rem;
  align-content: start;
}

.previews > .p-selectbutton {
  justify-self: start;
}

.stage {
  position: relative;
  aspect-ratio: 2 / 1;
  border-radius: 6px;
  background: var(--p-surface-800);
}
</style>
