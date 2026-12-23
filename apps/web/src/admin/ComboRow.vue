<template>
  <li class="combo">
    <div class="line">
      <Button
        class="play"
        :icon="playing ? 'pi pi-stop' : 'pi pi-play'"
        rounded
        :aria-label="`${t(playing ? 'sound.stop' : 'sound.play')} ${combo.label}`"
        :aria-pressed="playing"
        @click="toggle"
      />
      <span class="name">
        <b>{{ combo.label }}</b>
        <span class="tag">{{ t('sound.combo.tag') }}</span>
      </span>
      <span class="summary">{{ t('sound.combo.summary', { n: combo.steps.length, s: ((combo.duration_ms ?? 0) / 1000).toFixed(1) }) }}</span>
      <span class="actions">
        <Button icon="pi pi-pencil" severity="secondary" text rounded :aria-label="`${t('sound.combo.edit')} ${combo.label}`" @click="emit('edit')" />
        <Button
          ref="deleteButton"
          class="delete"
          icon="pi pi-trash"
          severity="secondary"
          text
          rounded
          :aria-label="`${t('sound.delete')} ${combo.label}`"
          @click="ask"
        />
      </span>
      <ul v-if="usedBy.length" class="used" :aria-label="t('sound.usedIn')">
        <li v-for="u in usedBy" :key="u">{{ u }}</li>
      </ul>
      <span v-else class="used unused">{{ t('sound.unused') }}</span>
    </div>
    <div v-if="confirming" class="confirm" role="group" :aria-label="t('sound.delete')" @keydown.esc.prevent.stop="cancel">
      <p v-if="usedBy.length">{{ t('sound.usedBy', { uses: formatList(usedBy) }) }}</p>
      <p v-else>{{ t('sound.notUsed') }}</p>
      <div class="buttons">
        <Button :label="t('sound.confirmDelete')" severity="danger" :disabled="busy" @click="remove" />
        <Button ref="cancelButton" :label="t('sound.cancel')" text @click="cancel" />
      </div>
    </div>
  </li>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, nextTick, onBeforeUnmount, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { api, client } from './api'
import { type Combo, previewKey, previewTimeline } from './combo'
import { previewUrl, stopPreview, toggleTimelinePreview } from './preview'
import { formatList } from '../format'

// Callbacks as props, not emits: Vue drops an unmounted component's emits, and a search can take the row away
// while its delete is on the way.
const props = defineProps<{ combo: Combo; usedBy: string[]; onDeleted: (combo: Combo) => unknown; onError: (e: unknown) => unknown }>()
const emit = defineEmits<{ edit: [] }>()
const { t } = useI18n()

const key = previewKey(props.combo.id)
const playing = computed(() => previewUrl.value === key)
const toggle = () => toggleTimelinePreview(key, previewTimeline(props.combo.steps, props.combo.volume))
onBeforeUnmount(() => stopPreview(key))

const confirming = ref(false)
const busy = ref(false)
const deleteButton = ref<{ $el: HTMLElement }>()
const cancelButton = ref<{ $el: HTMLElement }>()
async function ask() {
  confirming.value = true
  await nextTick()
  cancelButton.value?.$el.focus()
}
async function cancel() {
  confirming.value = false
  await nextTick()
  deleteButton.value?.$el.focus()
}
async function remove() {
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/sounds/{id}', { params: { path: { id: props.combo.id } } }))
    void props.onDeleted(props.combo)
  } catch (e) {
    props.onError(e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
.combo {
  padding: 0.75rem 1.25rem;
}

.line {
  display: grid;
  grid-template-columns: auto minmax(8rem, 1fr) minmax(10rem, 16rem) auto;
  align-items: center;
  gap: 0.375rem 1rem;
}

.name {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.625rem;
  min-width: 0;
  overflow-wrap: anywhere;
}

.tag {
  padding: 0.125rem 0.5rem;
  border-radius: 999px;
  background: var(--p-primary-color);
  color: var(--p-primary-contrast-color);
  font-size: 0.75rem;
}

.summary {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  font-variant-numeric: tabular-nums;
}

.actions {
  display: inline-flex;
  /* Delete stays clear of the button used all the time. */
  gap: 0.75rem;
}

.used {
  grid-column: 2 / -2;
  display: flex;
  flex-wrap: wrap;
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.unused {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.used li {
  padding: 0.125rem 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}

@container view (max-width: 45rem) {
  .line {
    grid-template-columns: auto minmax(0, 1fr) auto;
  }

  .summary,
  .used {
    grid-column: 2 / -1;
  }

  .actions {
    grid-column: 3;
    grid-row: 1;
  }
}

.confirm {
  margin-top: 0.75rem;
  overflow-wrap: anywhere;
}

.confirm p {
  margin: 0 0 0.5rem;
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}
</style>
