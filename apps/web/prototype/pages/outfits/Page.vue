<template>
  <!-- 虛擬形象 › 換裝: viewers pick an outfit with a reward, switched back after a while. Drawn ahead of its backend. -->
  <FullPage :status="t('avatar.outfits.summary')">
    <section class="outfits" aria-labelledby="av-veado">
      <FormPanel>
        <template #head>
          <div class="veado">
            <span class="badge tint-yellow" aria-hidden="true"><i class="pi pi-user"></i></span>
            <div>
              <h3 id="av-veado">veadotube mini</h3>
              <span class="muted"><span class="dot" aria-hidden="true"></span>{{ t('avatar.outfits.connected') }}</span>
            </div>
          </div>
          <SearchedList v-slot="{ items }" :items="outfits" :label="t('shownList.search.outfits')" :text="(name) => name">
          <div class="tiles">
            <button v-for="name in items" :key="name" type="button" :aria-pressed="outfits.indexOf(name) === current" @click="wear(outfits.indexOf(name))">
              <span :style="{ background: SWATCHES[outfits.indexOf(name) % SWATCHES.length] }"></span>
              <span class="name">{{ name }}</span>
              <i v-if="name === outfits[0]" class="pi pi-star-fill" role="img" :aria-label="t('avatar.outfits.default')" :title="t('avatar.outfits.default')"></i>
            </button>
          </div>
          </SearchedList>
        </template>
        <FormRow :label="t('avatar.outfits.reward')" input-id="av-reward">
          <Select v-model="reward" input-id="av-reward" :aria-label="t('avatar.outfits.reward')" :options="reward ? [reward] : []" />
        </FormRow>
        <FormRow :label="t('avatar.outfits.back')" input-id="av-back">
          <span class="unit-field">
            <InputNumber v-model="back" input-id="av-back" :min="0" :max="120" :max-fraction-digits="0" :use-grouping="false" />
            <span>{{ t('avatar.outfits.backUnit') }}</span>
          </span>
        </FormRow>
      </FormPanel>
    </section>
  </FullPage>
</template>

<script setup lang="ts">
import InputNumber from 'openvue/inputnumber'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import SearchedList from '../../../src/admin/SearchedList.vue'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { successToast } from '../../../src/admin/toasts'
import { grow, name } from '../../many'

// Swatch colours stand in for the outfits' pictures.
const SWATCHES = ['#3a2f5a', '#5a2f45', '#2f4b5a', '#4b4a2f']

const { t } = useI18n()
const toast = useToast()
const outfits = ref<string[]>([])
const current = ref(0)
const reward = ref<string>()
const back = ref(10)
function wear(i: number) {
  if (i === current.value) return
  current.value = i
  toast.add(successToast(t('avatar.outfits.worn', { name: outfits.value[i] })))
}
// Example data as the app's own preview, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) {
  void import('../../../src/admin/preview/scene').then((m) => {
    outfits.value = grow(m.outfits, Infinity, name)
    reward.value = m.outfitReward
  })
}
</script>

<style scoped>
.outfits {
  max-width: 60rem;
}

.veado {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  padding: 0.75rem 1rem;
}

.veado h3 {
  margin: 0;
  font-size: 1.0625rem;
}

.badge {
  display: grid;
  place-items: center;
  width: 2.25rem;
  height: 2.25rem;
  border-radius: 6px;
}

.dot {
  display: inline-block;
  width: 0.5rem;
  height: 0.5rem;
  margin-right: 0.375rem;
  border-radius: 999px;
  background: var(--p-green-500);
}

.tiles {
  display: flex;
  flex-wrap: wrap;
  gap: 0.75rem;
  padding: 0 1rem 0.5rem;
}

.tiles button {
  display: grid;
  justify-items: center;
  gap: 0.375rem;
  padding: 0.5rem;
  border: 2px solid transparent;
  border-radius: 6px;
  background: var(--p-surface-800);
  color: inherit;
  font: inherit;
  font-size: 0.875rem;
  cursor: pointer;
}

.tiles button[aria-pressed='true'] {
  border-color: var(--p-yellow-500);
}

.tiles button > span:first-child {
  width: 4.5rem;
  height: 4.5rem;
  border-radius: 4px;
}

.tiles .pi {
  color: var(--p-yellow-500);
  font-size: 0.75rem;
}

.muted {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* As the single-file prototype, a narrow window puts each label over its field. */
@media (max-width: 900px) {
  :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }

  :deep(.form-row:not(.end) .hint) {
    grid-column: 1;
  }
}
</style>
