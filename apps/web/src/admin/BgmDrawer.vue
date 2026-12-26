<template>
  <AppDrawer id="bgm" :title="title" full-page="/music">
    <template #actions>
      <ObsStatusLink overlay="/overlay/bgm/" />
      <DrawerNotice />
    </template>
    <template #now>
      <MusicPlayer :event="live.bgm" :playlists="playlists" @error="failed" />
      <template v-if="on.length">
        <h3>{{ t('music.rules.heading') }}</h3>
        <ul class="rules">
          <li v-for="r in firstKeeping(on, DRAWER_ROWS, isPlaying)" :key="r.id">
            <span class="what">{{ formatList(r.scenes) }} <span class="muted">→ {{ playlistOf(r) }}</span></span>
            <span v-if="isPlaying(r)" class="playing state">{{ t('music.rules.playing') }}</span>
            <span v-else-if="r.playlist && r.autoplay" class="muted state">{{ t('music.rules.autoplay') }}</span>
          </li>
        </ul>
        <DrawerMore :total="on.length" to="/music" />
      </template>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatList } from '../format'
import type { Schemas } from './api'
import AppDrawer from './AppDrawer.vue'
import { DRAWER_ROWS } from './drawer'
import DrawerMore from './DrawerMore.vue'
import DrawerNotice from './DrawerNotice.vue'
import type { LiveState } from './liveState'
import { useHomeDrawer } from './homeDrawer'
import { playingRule } from './music'
import MusicPlayer from './MusicPlayer.vue'
import ObsStatusLink from './ObsStatusLink.vue'
import { firstKeeping } from './tabs'

type Rule = Schemas['SceneRuleBody']
const props = defineProps<{ title: string; live: LiveState; playlists: Schemas['MusicPlaylist'][]; rules: Rule[] }>()
const { t } = useI18n()
const { failed } = useHomeDrawer()
// Names are text only. A rule still without a scene does nothing, as one that is off.
const on = computed(() => props.rules.filter((r) => r.enabled && r.scenes.length))
const isPlaying = (r: Rule) => playingRule(props.live.bgm?.payload) === r.id
const playlistOf = (r: Rule) => (r.playlist ? props.playlists.find((p) => p.id === r.playlist)?.name : t('music.rules.silent'))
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

h3 {
  margin: 0.75rem 0 0.375rem;
  font-size: 0.9375rem;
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

.state {
  font-size: 0.8125rem;
}

.playing {
  color: var(--p-green-400);
}
</style>
