<template>
  <!-- SO: shoutouts that play the other channel's clip on screen. Drawn ahead of its backend (dev mode only). -->
  <FullPage :status="t('shoutouts.summary')">
    <div class="shoutouts">
      <section class="tbl-wrap" aria-labelledby="so-player">
        <h3 id="so-player" class="tbl-head">{{ t('shoutouts.player') }}</h3>
        <div v-if="preview" class="playing">
          <b>{{ t('shoutouts.clipOf', { channel: preview.playing.channel, clip: preview.playing.clip }) }}</b>
          <span class="muted">{{ t('shoutouts.playingNote', { n: preview.playing.queued }) }}</span>
          <span class="muted">{{ preview.playing.at }} / {{ preview.playing.length }}</span>
        </div>
        <p v-else class="empty-cell">{{ t('shoutouts.nothingPlaying') }}</p>
      </section>
      <section class="tbl-wrap" aria-labelledby="so-session">
        <h3 id="so-session" class="tbl-head">{{ t('shoutouts.session') }}</h3>
        <table v-if="preview" class="table">
          <thead>
            <tr>
              <th scope="col">{{ t('shoutouts.time') }}</th>
              <th scope="col">{{ t('shoutouts.channel') }}</th>
              <th scope="col">{{ t('shoutouts.clip') }}</th>
              <th scope="col"><span class="sr-only">{{ t('shoutouts.replay') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="s in preview.shoutouts" :key="s.at">
              <td class="muted">{{ s.at }}</td>
              <td>{{ s.channel }} <Tag v-if="s.auto" :value="t('shoutouts.auto')" severity="secondary" /></td>
              <td :class="{ muted: !s.clip }">{{ s.clip || t('shoutouts.noClip') }}</td>
              <td class="end"><Button :label="t('shoutouts.replay')" text size="small" disabled /></td>
            </tr>
          </tbody>
        </table>
        <p v-else class="empty-cell">{{ t('shoutouts.none') }}</p>
      </section>
      <FormPanel :heading="t('shoutouts.settings')">
        <FormRow :label="t('shoutouts.onRaid')" label-id="so-on-raid" end>
          <ToggleSwitch disabled aria-labelledby="so-on-raid" />
        </FormRow>
        <FormRow :label="t('shoutouts.longest')" input-id="so-longest">
          <span class="unit-field">
            <InputNumber v-model="longest" input-id="so-longest" :min="5" :max="60" :use-grouping="false" />
            <span>{{ t('shoutouts.seconds') }}</span>
          </span>
        </FormRow>
        <FormRow :label="t('shoutouts.recent')" input-id="so-recent">
          <span class="unit-field">
            <InputNumber v-model="recent" input-id="so-recent" :min="1" :max="365" :use-grouping="false" />
            <span>{{ t('shoutouts.days') }}</span>
          </span>
        </FormRow>
        <template #foot>
          <span class="note">{{ t('shoutouts.commands') }}</span>
        </template>
      </FormPanel>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import InputNumber from 'primevue/inputnumber'
import Button from 'primevue/button'
import Tag from 'primevue/tag'
import ToggleSwitch from 'primevue/toggleswitch'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'

const { t } = useI18n()
const longest = ref(60)
const recent = ref(90)
const preview = shallowRef<typeof import('./preview/viewers')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/viewers').then((m) => (preview.value = m))
</script>

<style scoped>
.end {
  text-align: end;
}

.muted {
  color: var(--p-text-muted-color);
}

.playing {
  display: grid;
  gap: 0.25rem;
  padding: 0.75rem;
}

.shoutouts {
  display: grid;
  gap: 1rem;
  max-width: 72rem;
}

.shoutouts .tbl-wrap {
  margin-top: 0;
}

.unit-field {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.unit-field :deep(.p-inputnumber-input) {
  width: 5rem;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
