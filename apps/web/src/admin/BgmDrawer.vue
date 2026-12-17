<template>
  <AppDrawer id="bgm" :title="title" full-page="/music">
    <template #actions>
      <ObsStatusLink overlay="/overlay/bgm/" />
      <DrawerNotice />
    </template>
    <template #now>
      <MusicPlayer :event="live.bgm" :playlists="playlists" @error="failed" />
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import type { Schemas } from './api'
import AppDrawer from './AppDrawer.vue'
import DrawerNotice from './DrawerNotice.vue'
import type { LiveState } from './liveState'
import { useHomeDrawer } from './homeDrawer'
import MusicPlayer from './MusicPlayer.vue'
import ObsStatusLink from './ObsStatusLink.vue'

defineProps<{ title: string; live: LiveState; playlists: Schemas['MusicPlaylist'][] }>()
const { failed } = useHomeDrawer()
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
</style>
