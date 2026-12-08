<template>
  <!-- A turned-off feature's page (address, back button, bookmark): it keeps its address and says so, in place of the
       page, which neither loads nor calls anything. -->
  <main class="feature-off">
    <div class="off-card">
      <i class="pi pi-power-off" aria-hidden="true"></i>
      <h1 ref="titleEl" tabindex="-1">{{ t('features.offPage', { name }) }}</h1>
      <Button :label="t('features.toSettings')" severity="secondary" @click="toSettings" />
    </div>
  </main>
</template>

<script setup lang="ts">
import Button from 'primevue/button'
import { computed, onMounted, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { FEATURES, type Feature } from './features'
import { tabPage } from './tabs'

const props = defineProps<{ feature: Feature }>()
const { t } = useI18n()
const router = useRouter()
const titleEl = ref<HTMLElement>()
// A page opened by other features' modules has no feature name of its own: it goes by its tab's.
const name = computed(() => {
  const page = props.feature.openWith && tabPage(props.feature.pages[0])
  return page ? t(page.label) : t(`features.${props.feature.id}.name`)
})

// The feature list lands on the feature's row (FeatureList.vue); a page opened by other features' modules (兌換播放:
// sound or media) has no row of its own, so it lands on the first of those.
const row = () => (props.feature.openWith && FEATURES.find((f) => f.module && props.feature.openWith!.includes(f.module))) || props.feature
const toSettings = () => router.push({ path: '/settings/features', hash: `#feat-${row().id}` })

onMounted(() => titleEl.value?.focus())
</script>

<style scoped>
.off-card {
  max-width: 40rem;
  margin: 1rem auto 0;
  display: grid;
  justify-items: center;
  gap: 0.75rem;
  padding: 2.5rem 1.5rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--p-surface-900);
  text-align: center;
}

.off-card i {
  font-size: 1.75rem;
  color: var(--p-text-muted-color);
}

.off-card h1 {
  margin: 0;
  font-size: 1.125rem;
}

.off-card h1:focus {
  outline: none;
}
</style>
