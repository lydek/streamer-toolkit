<template>
  <!-- A page's skip link is teleported here, so it stays the first Tab stop ahead of the app bar. -->
  <div id="skip-links"></div>
  <div class="app-shell">
    <div class="app-main">
      <!-- First-run setup is a page of its own: no app bar or chat panel around it. -->
      <AppBar v-if="!bare" />
      <!-- A turned-off feature's page keeps its address and says so in place of the page. -->
      <FeatureOffPage v-if="closed" :key="closed.id" :feature="closed" />
      <RouterView v-else />
    </div>
    <ChatDock v-if="!bare" />
  </div>
  <CloseHint />
  <ToastLayer />
  <ScopePicker />
</template>

<script setup lang="ts">
import AppBar from './AppBar.vue'
import ChatDock from './ChatDock.vue'
import { applyTextSize, useTextSize } from './textsize'
import CloseHint from './CloseHint.vue'
import ScopePicker from './ScopePicker.vue'
import ToastLayer from './ToastLayer.vue'
import { computed, watchEffect } from 'vue'
import FeatureOffPage from './FeatureOffPage.vue'
import { closedFeature, useModules } from './features'
import { useAppEvents } from './appEvents'
import { useRoute } from 'vue-router'
import { measureUnmeasured } from './sounds'
import { useGrant } from './scopes'

// Live events are handled here, so they run on every page, the bare setup page too.
useAppEvents()
// Features ticked in the permission list turn on after the sign-in, whichever page started it.
useGrant()

const route = useRoute()
const bare = computed(() => route.path === '/setup')
// Follows the switches: turning the feature on or off elsewhere swaps the page and the notice without reloading.
const { hidden } = useModules()
const closed = computed(() => closedFeature(route.matched.at(-1)?.path ?? route.path, hidden.value))

// The saved text size applies to the whole window.
const textSize = useTextSize()
watchEffect(() => applyTextSize(textSize.value))

// Sounds imported before their length was kept get measured once; failures are retried the next time.
void measureUnmeasured().catch(() => {})
</script>

<style>
/* Pages on the left, the docked chat panel (when open on a wide window) on the right. */
.app-shell {
  display: flex;
  align-items: flex-start;
}

.app-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
}

/* A page sizes by its container (`container: inline-size`, so no width of its own) and centers with auto margins,
   which in this column would shrink it to nothing: it takes the full width, up to its max-width. */
.app-main > main {
  box-sizing: border-box;
  width: 100%;
}

/* Room for the closed chat panel's tab (ChatDock.vue), so it covers nothing. */
.app-shell:has(> .chat-rail) > .app-main {
  padding-right: 2.25rem;
}
.app-shell:has(> .chat-rail.left) > .app-main {
  padding-right: 0;
  padding-left: 2.25rem;
}
</style>
