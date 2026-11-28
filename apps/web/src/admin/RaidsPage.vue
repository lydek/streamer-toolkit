<template>
  <!-- 揪團: start a raid from the toolkit. Drawn ahead of its backend (dev mode only). -->
  <FullPage :status="t('raids.summary')">
    <div class="raids">
      <div class="split">
        <FormPanel :heading="t('raids.to')">
          <FormRow :label="t('raids.channel')" input-id="raid-channel">
            <InputText id="raid-channel" :placeholder="t('raids.channelHint')" />
          </FormRow>
          <FormRow :label="t('raids.before')" label-id="raid-before" top>
            <div class="checks" role="group" aria-labelledby="raid-before">
              <span v-for="b in BEFORE" :key="b" class="check">
                <Checkbox v-model="before" :input-id="`raid-${b}`" :value="b" />
                <label :for="`raid-${b}`">{{ t(`raids.beforeItems.${b}`) }}</label>
              </span>
            </div>
          </FormRow>
          <template #foot>
            <Button :label="t('raids.cancel')" severity="secondary" disabled />
            <Button :label="t('raids.start')" disabled />
          </template>
        </FormPanel>
        <section class="tbl-wrap" aria-labelledby="raid-random">
          <div class="tbl-top">
            <h3 id="raid-random" class="tbl-head">{{ t('raids.random') }}</h3>
            <Button :label="t('raids.pick')" severity="secondary" disabled />
          </div>
          <ul v-if="preview" class="live">
            <li v-for="c in preview.liveChannels" :key="c.login">
              <span><b>{{ c.login }}</b> <span class="muted">· {{ t('raids.liveLine', { category: c.category, n: c.viewers }) }}</span></span>
              <Button :label="t('raids.choose')" text size="small" disabled />
            </li>
          </ul>
          <p :class="preview ? 'note pad' : 'empty-cell'">{{ t('raids.randomHint') }}</p>
        </section>
      </div>
      <p class="note">{{ t('raids.scopes') }}</p>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'primevue/button'
import Checkbox from 'primevue/checkbox'
import InputText from 'primevue/inputtext'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'

const BEFORE = ['credits', 'announce']

const { t } = useI18n()
const before = ref([...BEFORE])
const preview = shallowRef<typeof import('./preview/viewers')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/viewers').then((m) => (preview.value = m))
</script>

<style scoped>
.live {
  margin: 0;
  padding: 0;
  list-style: none;
}

.live li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.25rem 1rem;
  padding: 0.375rem 0.75rem;
  border-top: 1px solid var(--p-content-border-color);
}

.muted {
  color: var(--p-text-muted-color);
}

.pad {
  padding: 0 0.75rem 0.75rem;
}

.raids {
  max-width: 72rem;
}

.split {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
  gap: 1rem;
  align-items: start;
}

.split .tbl-wrap {
  margin-top: 0;
}

.checks {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1.25rem;
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.note {
  margin: 0.75rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
