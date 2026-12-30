<template>
  <!-- The default card template with the content typed under 卡片樣式, drawn in TemplateCanvas's sandboxed frame. -->
  <section class="previews" :aria-label="t('cardStyle.preview')">
    <div class="tools">
      <SelectButton v-model="sample" :options="SAMPLES" option-label="label" option-value="value" :allow-empty="false" :aria-label="t('cardStyle.previewMode')" />
      <StampAt v-if="sample === 'new'" :stamped="cardNumbers(look).stamped" @pick="pickStamp" />
    </div>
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
import { cardNumbers } from '../template-editor/cards'
import { KINDS } from '../template-editor/model'
import { library, lookOf, shownOf } from '../template-editor/store'
import StampAt from '../template-editor/StampAt.vue'
import TemplateCanvas from '../template-editor/TemplateCanvas.vue'

const { t } = useI18n()
const SAMPLES = KINDS.checkin.samples.map(([value, label]) => ({ value, label }))
const sample = ref('new')
// This preview's own number: the one picked in the editor stays there.
const stampAt = ref<number>()
const runs = ref(0)
const look = computed(() => ({ ...(shownOf(library.defaults.checkin) ?? lookOf(library.defaults.checkin)), sample: sample.value, stampAt: stampAt.value }))
watch(sample, () => runs.value++)

function pickStamp(value: number) {
  stampAt.value = value
  runs.value++
}
</script>

<style scoped>
.previews {
  display: grid;
  gap: 0.75rem;
  align-content: start;
}

.tools {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
}

.stage {
  position: relative;
  aspect-ratio: 2 / 1;
  border-radius: 6px;
  background: var(--p-surface-800);
}
</style>
