<template>
  <!-- Where this overlay is in OBS, linking to the OBS sources page that adds or removes it. -->
  <!-- Green in a scene on air, yellow in OBS but not on air or added twice, grey not added or OBS down. The words say which,
       so the colour is not the only sign. -->
  <RouterLink v-if="presence.kind !== 'checking'" to="/obs-sources" class="obs-status" :class="presenceTint(presence)">{{ label ? `${label} · ${text}` : text }}</RouterLink>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { obsPresence, presenceTint, useObsSources } from '../../../src/admin/obsSources'
import { obsConnected } from '../../../src/admin/status'

/** The overlay's path, e.g. `/overlay/chat/`; a leaderboard's carries its board and period. */
// Prototype only: `label` names the overlay inside the chip, as the old file's "點歌 Overlay · …".
const props = defineProps<{ overlay: string; label?: string }>()
const { t } = useI18n()
const data = useObsSources()

// OBS just connected: what it has now, not what an earlier read saw.
watch(obsConnected, (up) => {
  if (up) useObsSources(true)
})

// Prototype only: the old file's chips keep naming the demo scenes while its top bar says OBS is not connected.
const presence = computed(() => obsPresence(props.overlay, data.value, true))
// OBS is up but the last read is from before it was (a recent one is reused) or failed: read again now, then every
// couple of seconds until one shows OBS, so the link never stays hidden.
let retry: number | undefined
watch(
  () => presence.value.kind === 'checking',
  (checking) => {
    window.clearInterval(retry)
    if (!checking) return
    useObsSources(true)
    retry = window.setInterval(() => useObsSources(true), 2000)
  },
  { immediate: true },
)
onBeforeUnmount(() => window.clearInterval(retry))
const text = computed(() => {
  const p = presence.value
  if (p.kind === 'checking') return ''
  if (p.kind === 'duplicate') return t('obsStatus.duplicate', { n: p.sources })
  if (p.kind === 'in') return t('obsStatus.in', { n: p.scenes, live: t(p.live ? 'obsStatus.withLive' : 'obsStatus.withoutLive') })
  return t(`obsStatus.${p.kind}`)
})
</script>

<style scoped>
.obs-status {
  display: inline-flex;
  align-items: center;
  max-width: 100%;
  padding: 0.125rem 0.625rem;
  border-radius: 999px;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  text-decoration: none;
}

.obs-status.green {
  color: var(--p-green-400);
}

.obs-status.yellow {
  color: var(--p-yellow-400);
}

/* In a drawer it starts on the edge like the rest. */
.drawer-content .obs-status {
  padding-inline: 0;
}

.obs-status:hover {
  text-decoration: underline;
}
</style>
