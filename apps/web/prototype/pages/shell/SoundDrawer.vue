<template>
  <AppDrawer id="sound" :title="title" full-page="/sounds">
    <template #actions>
      <ObsStatusLink overlay="/overlay/sound/" />
      <DrawerNotice />
    </template>
    <template #now>
      <p v-if="sounds.state === 'failed'" role="alert">{{ t('sound.loadFailed') }}</p>
      <p v-else-if="sounds.state === 'loading'">{{ t('app.loading') }}</p>
      <template v-else-if="sounds.state === 'ready'">
        <p v-if="!sounds.items.length">{{ t('sound.empty') }}</p>
        <!-- Each sound plays in OBS at once, as from the sound page; a failure shows above. -->
        <p v-if="sounds.items.length" class="hint">{{ t('appBar.drawer.soundHint') }}</p>
        <ul v-if="sounds.items.length" class="sound-list" :aria-label="t('appBar.drawer.soundHint')">
          <li v-for="s in sounds.items.slice(0, DRAWER_ROWS)" :key="s.id">
            <Button :label="s.label" icon="pi pi-play" size="small" severity="secondary" @click="play(s)" />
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
import { DRAWER_ROWS } from '../../../src/admin/drawer'
import DrawerMore from '../../../src/admin/DrawerMore.vue'
import type { Schemas } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import { testSound } from '../../../src/admin/simulate'

defineProps<{ title: string; sounds: { state: 'loading' | 'failed' } | { state: 'ready'; items: Schemas['Sound'][] } }>()
const { t } = useI18n()
const { notify, failed } = useHomeDrawer()
const play = (s: Schemas['Sound']) => testSound(s.id).then(() => notify(t('appBar.drawer.played', { name: s.label }), false), failed)
</script>

<style scoped>
.hint {
  color: var(--p-text-muted-color);
}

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
