<template>
  <!-- 模式: one switch for the scene, sound and music of a part of the stream. -->
  <!-- Its own notice: the saved modes stay readable without OBS. -->
  <FullPage without-obs :status="t('modes.summary')">
    <section ref="root" class="modes" aria-labelledby="modes-heading">
      <p v-if="obsConnected === false" class="banner error page" role="status">
        <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
        <span>{{ t('modes.obsDown') }}</span>
        <RouterLink to="/settings/connections#obs" class="p-button p-button-sm p-button-secondary">{{ t('modes.connect') }}</RouterLink>
      </p>
      <LoadFailed v-if="failed" :message="failed" @retry="load" />
      <div class="head">
        <h3 id="modes-heading" class="sr-only">{{ t('pages.modes.name') }}</h3>
        <!-- A disabled button gets no pointer events, so the reason is on its wrapper. -->
        <span :title="full ? t('modes.full', { max: MAX_MODES }) : undefined">
          <Button :label="t('modes.fromObs')" icon="pi pi-camera" severity="secondary" :disabled="!connected || full || !loaded" @click="dialog?.open('obs')" />
        </span>
        <span :title="full ? t('modes.full', { max: MAX_MODES }) : undefined">
          <Button class="add" :label="t('modes.add')" icon="pi pi-plus" :disabled="!connected || full || !loaded" @click="dialog?.open()" />
        </span>
      </div>
      <ul v-if="modes.length" class="grid">
        <li v-for="m in modes" :key="m.id" :class="{ on: m.id === active }">
          <div class="top">
            <i :class="`pi pi-${m.icon}`" aria-hidden="true"></i><b>{{ m.name }}</b>
            <Tag v-if="m.id === active" :value="t('modes.inUse')" severity="success" />
          </div>
          <ul>
            <li v-for="l in summaryOf(m, playlists, t)" :key="l">{{ l }}</li>
            <li v-for="(x, i) in missingIn(m, live.obsState, playlists)" :key="`${x.kind}-${i}`">
              {{ t(`modes.missing.${x.kind}`, { name: x.name }) }} <Tag :value="t('modes.gone')" severity="warn" />
            </li>
          </ul>
          <div class="act">
            <Button
              :label="t('modes.apply')"
              size="small"
              :icon="applying === m.id ? 'pi pi-spin pi-spinner' : undefined"
              :aria-label="t('modes.applyOf', { name: m.name })"
              :aria-disabled="!!applying || undefined"
              :disabled="!connected"
              @click="apply(m)"
            />
            <Button class="edit" :label="t('modes.edit')" text size="small" :aria-label="t('modes.editOf', { name: m.name })" @click="dialog?.open(m)" />
          </div>
        </li>
      </ul>
      <div v-else-if="loaded" class="tbl-wrap">
        <div class="empty"><i class="pi pi-sliders-v" aria-hidden="true"></i><b>{{ t('modes.empty') }}</b></div>
      </div>
    </section>
    <ModeDialog ref="dialog" :modes="modes" :obs="live.obsState" :playlists="playlists" @saved="load" @deleted="removed" />
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Tag from 'openvue/tag'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { api, client } from './api'
import FullPage from './FullPage.vue'
import LoadFailed from './LoadFailed.vue'
import ModeDialog from './ModeDialog.vue'
import { MAX_MODES, missingIn, type Mode, type Playlist, summaryOf } from './modes'
import { obsConnected } from './status'
import { useApplyMode, useModes } from './useModes'

const { t } = useI18n()
const { modes, active, loaded, failed, live, load } = useModes()
const { applying, apply } = useApplyMode()
const connected = computed(() => live.value.obsState?.scene != null)

const playlists = ref<Playlist[]>()
const full = computed(() => modes.value.length >= MAX_MODES)
const dialog = ref<InstanceType<typeof ModeDialog>>()
const root = ref<HTMLElement>()

void api(client.GET('/api/admin/music'))
  .then((m) => (playlists.value = m.playlists))
  .catch(() => {})

// The deleted card's button is gone: the next card takes the focus, else 新增模式, else the page's heading.
async function removed(list: Mode[], index: number) {
  modes.value = list
  void load()
  await nextTick()
  const cards = root.value?.querySelectorAll<HTMLElement>('button.edit')
  const next = cards?.[Math.min(index, cards.length - 1)]
  const add = root.value?.querySelector<HTMLButtonElement>('button.add')
  ;(next ?? (add && !add.disabled ? add : root.value?.closest('main')?.querySelector('h1')))?.focus()
}
</script>

<style scoped>
.modes {
  max-width: 72rem;
}

.head {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
}

.grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(17rem, 100%), 1fr));
  gap: 0.75rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

@media (max-width: 600px) {
  .head {
    justify-content: flex-start;
  }

  .grid {
    grid-template-columns: minmax(0, 1fr);
  }
}

.grid > li {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  padding: 0.875rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
  background: var(--p-content-background);
}

.grid > li.on {
  border-color: var(--p-green-400);
}

.top,
.act {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

/* A long name wraps, not this. */
.top > .p-tag {
  flex: none;
  white-space: nowrap;
}

.grid ul {
  flex: 1;
  margin: 0;
  padding-inline-start: 1.1rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
