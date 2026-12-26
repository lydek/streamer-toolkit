<template>
  <!-- The Twitch permissions to tick, one row per feature: in the list before a sign-in and on the setup's own step. -->
  <ul class="pick">
    <li>
      <Checkbox :model-value="true" binary disabled input-id="scope-base" />
      <label for="scope-base">
        <span>{{ t('features.scopes.base') }}</span>
        <code>{{ formatList([...BASE_SCOPES]) }}</code>
      </label>
    </li>
    <li v-for="f in scopeChoices()" :key="f.id" :data-feature="f.id">
      <Checkbox v-model="ticked" :value="f.id" :input-id="`scope-${f.id}`" :disabled="!f.module && !f.optional" />
      <label :for="`scope-${f.id}`">
        <span>{{ t(`features.${f.id}.name`) }}</span>
        <small>{{ t(`features.${f.id}.desc`) }}</small>
        <code>{{ formatList(f.scopes) }}</code>
      </label>
    </li>
  </ul>
</template>

<script setup lang="ts">
import Checkbox from 'openvue/checkbox'
import { useI18n } from 'vue-i18n'
import { formatList } from '../format'
import { scopeChoices } from './scopes'
import { BASE_SCOPES } from './twitch'

/** The ticked features' ids. */
const ticked = defineModel<string[]>({ required: true })
const { t } = useI18n()
</script>

<style scoped>
.pick {
  display: grid;
  gap: 0.25rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.pick li {
  display: flex;
  gap: 0.75rem;
  align-items: flex-start;
  padding: 0.375rem 0.25rem;
}

.pick label {
  display: grid;
  gap: 0.125rem;
  min-width: 0;
}

.pick small,
.pick code {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.pick code {
  overflow-wrap: anywhere;
}
</style>
