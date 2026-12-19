<template>
  <!-- What the upload accepts: kept in step with crates/host/src/card_packs.rs. -->
  <AppDialog ref="dialog" class="sheet pack-help" aria-labelledby="pack-help-title">
    <h2 id="pack-help-title">{{ t('cardStyle.packs.format.title') }}</h2>
    <dl>
      <dt>{{ t('cardStyle.packs.format.files') }}</dt>
      <dd>
        <ul>
          <li>
            <code>pack.json</code>{{ ' ' }}
            <i18n-t keypath="cardStyle.packs.format.manifest" scope="global">
              <template #example><code>{{ MANIFEST }}</code></template>
            </i18n-t>
          </li>
          <li>
            <code>index.html</code>{{ ' ' }}
            <i18n-t keypath="cardStyle.packs.format.markup" scope="global">
              <template #stage><code>data-card-stage</code></template>
              <template #card><code>&lt;template data-card&gt;</code></template>
            </i18n-t>
          </li>
          <li>
            <i18n-t keypath="cardStyle.packs.format.fields" scope="global">
              <template #attr><code>data-field</code></template>
            </i18n-t>
            <template v-for="f in FIELDS" :key="f"><code>{{ f }}</code>{{ ' ' }}</template>
          </li>
          <li>{{ t('cardStyle.packs.format.assets') }}</li>
        </ul>
      </dd>
      <dt>{{ t('cardStyle.packs.format.refused') }}</dt>
      <dd>
        <i18n-t keypath="cardStyle.packs.format.refusedList" scope="global">
          <template #js><code>.js</code> <code>.mjs</code></template>
          <template #html><code>index.html</code></template>
          <template #script><code>&lt;script&gt;</code></template>
          <template #on><code>on*=</code></template>
          <template #url><code>javascript:</code></template>
          <template #tags><code>&lt;iframe&gt;</code> <code>&lt;base&gt;</code> <code>&lt;meta&gt;</code></template>
          <template #reserved><code>CON</code> <code>NUL</code></template>
          <template #chars><code>&lt;&gt;"|?*</code></template>
        </i18n-t>
      </dd>
      <dt>{{ t('cardStyle.packs.format.size') }}</dt>
      <dd>{{ t('cardStyle.packs.format.sizeLimits', { mb: mb(limits.checkin.cardPackMaxBytes) }) }}</dd>
      <dt>{{ t('cardStyle.packs.format.how') }}</dt>
      <dd>
        <i18n-t keypath="cardStyle.packs.format.howSteps" scope="global">
          <template #html><code>index.html</code></template>
        </i18n-t>
      </dd>
    </dl>
    <div class="buttons sheet-actions">
      <Button :label="t('cardStyle.packs.sample')" icon="pi pi-download" severity="secondary" @click="sample" />
      <Button :label="t('cardStyle.packs.format.close')" autofocus @click="dialog!.close()" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from './AppDialog.vue'
import limits from '../api/limits.json'
import { mb } from '../errorLimits'

const FIELDS = ['title', 'description', 'name', 'count', 'banner', 'avatar', 'slots']

const emit = defineEmits<{ sample: [] }>()
const { t } = useI18n()
const MANIFEST = `{"name": "${t('cardStyle.packs.format.manifestExampleName')}"}`
const dialog = ref<InstanceType<typeof AppDialog>>()

function sample() {
  dialog.value!.close()
  emit('sample')
}

defineExpose({ open: () => dialog.value!.open() })
</script>

<style scoped>
.pack-help {
  width: min(40rem, calc(100vw - 2rem));
  max-width: calc(100vw - 2rem);
  border: 1px solid var(--p-content-border-color);
  border-radius: var(--p-content-border-radius);
  background: var(--p-content-background);
  color: var(--p-text-color);
}

h2 {
  margin-top: 0;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-top: 1.25rem;
}

dl {
  display: grid;
  grid-template-columns: max-content minmax(0, 1fr);
  gap: 0.75rem 1rem;
  margin: 0;
}

dt {
  color: var(--p-text-muted-color);
}

dd {
  margin: 0;
  overflow-wrap: anywhere;
}

ul {
  display: grid;
  gap: 0.375rem;
  margin: 0;
  padding-left: 1.25rem;
}
</style>
