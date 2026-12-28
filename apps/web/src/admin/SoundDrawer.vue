<template>
  <AppDrawer id="sound" :title="title" full-page="/sounds">
    <template #actions>
      <ObsStatusLink overlay="/overlay/sound/" />
    </template>
    <template #now>
      <LoadFailed v-if="sounds.state === 'failed'" :message="t('sound.loadFailed')" @retry="onRetry" />
      <p v-else-if="sounds.state === 'loading'">{{ t('app.loading') }}</p>
      <template v-else-if="sounds.state === 'ready'">
        <p v-if="!sounds.items.length">{{ t('sound.empty') }}</p>
        <!-- Each sound plays in OBS at once, as from the sound page; a failure shows above. -->
        <ul v-else class="sound-list">
          <li v-for="s in sounds.items.slice(0, DRAWER_ROWS)" :key="s.id">
            <Button :label="s.label" icon="pi pi-play" size="small" severity="secondary" @click="play(s.id)" />
          </li>
        </ul>
        <DrawerMore :total="sounds.items.length" to="/sounds" />
      </template>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useI18n } from 'vue-i18n'
import { DRAWER_ROWS } from './drawer'
import DrawerMore from './DrawerMore.vue'
import type { Schemas } from './api'
import AppDrawer from './AppDrawer.vue'
import { useHomeDrawer } from './homeDrawer'
import LoadFailed from './LoadFailed.vue'
import ObsStatusLink from './ObsStatusLink.vue'
import { testSound } from './simulate'

defineProps<{ title: string; sounds: { state: 'loading' | 'failed' } | { state: 'ready'; items: Schemas['Sound'][] }; onRetry: () => unknown }>()
const { t } = useI18n()
const { notify, failed } = useHomeDrawer()
const play = (id: string) => testSound(id).then(() => notify(t('sound.playedInObs'), false), failed)
</script>

<style scoped>
.sound-list {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  margin: 0;
  padding: 0;
  list-style: none;
  overflow-wrap: anywhere;
}
</style>
