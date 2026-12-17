<template>
  <AppDrawer id="bgm" :title="title" full-page="/music">
    <template #actions>
      <ObsStatusLink overlay="/overlay/bgm/" />
      <DrawerNotice />
    </template>
    <template #now>
      <MusicPlayer :event="live.bgm" :playlists="playlists" @error="failed" />
      <template v-if="rules.length">
        <h4>{{ t('appBar.drawer.sceneRules') }}</h4>
        <ul class="rules">
          <li v-for="r in shownRules" :key="r.id">
            <span class="what">{{ r.scenes.join('、') }} <span class="muted">→ {{ playlistName(r) }}</span></span>
            <span v-if="live.bgm?.payload.rule?.id === r.id" class="on">{{ t('appBar.drawer.playing') }}</span>
            <span v-else class="muted">{{ r.playlist && r.autoplay ? t('appBar.drawer.autoplay') : '—' }}</span>
          </li>
        </ul>
        <DrawerMore :total="rules.length" to="/music" />
      </template>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import { computed, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import DrawerMore from '../../../src/admin/DrawerMore.vue'
import { type Schemas, api, client } from '../../../src/admin/api'
import { DRAWER_ROWS, useDrawer } from '../../../src/admin/drawer'
import { firstKeeping } from '../../../src/admin/tabs'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import type { LiveState } from '../../../src/admin/liveState'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import MusicPlayer from '../../../src/admin/MusicPlayer.vue'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'

const props = defineProps<{ title: string; live: LiveState; playlists: Schemas['MusicPlaylist'][] }>()
const { failed } = useHomeDrawer()
const { t } = useI18n()
const drawer = useDrawer()
const rules = shallowRef<Schemas['SceneRuleBody'][]>([])
watch(drawer.current, async (id) => {
  if (id === 'bgm') rules.value = await api(client.GET('/api/admin/music')).then((m) => m.scene_rules.filter((r) => r.enabled), (e) => (failed(e), []))
}, { immediate: true })
const shownRules = computed(() => firstKeeping(rules.value, DRAWER_ROWS, (r) => r.id === props.live.bgm?.payload.rule?.id))
const playlistName = (r: Schemas['SceneRuleBody']) =>
  r.playlist ? (props.playlists.find((p) => p.id === r.playlist)?.name ?? r.name) : t('appBar.drawer.silent')
</script>

<style scoped>
/* The player lays itself out by the page's width; a drawer is narrow however wide the page is. */
.player-card {
  container-type: inline-size;
}

.player-card :deep(.player) {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 1rem;
}

/* Large text in a narrow drawer: the cover sits over the player instead of taking its width. */
@container (max-width: 16rem) {
  .player-card :deep(.player) {
    grid-template-columns: minmax(0, 1fr);
  }
}

.player-card :deep(.player > :is(.controls, .pl-vol)) {
  grid-column: 1 / -1;
  flex-wrap: wrap;
  min-width: 0;
}

.player-card :deep(.pl-title) {
  flex: 1 1 100%;
  grid-template-columns: minmax(0, 1fr);
}

.player-card :deep(:is(.now, .where)) {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

h4 {
  margin: 0.75rem 0 0.375rem;
}

.rules {
  display: grid;
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.rules li {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.what {
  flex: 1;
  min-width: 0;
  overflow-wrap: anywhere;
}

.muted {
  color: var(--p-text-muted-color);
}

.on {
  color: var(--p-green-400);
  font-size: 0.8125rem;
}
</style>
