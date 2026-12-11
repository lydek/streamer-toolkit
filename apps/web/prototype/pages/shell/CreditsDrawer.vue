<template>
  <AppDrawer id="credits" :title="title" full-page="/credits">
    <template #actions>
      <ObsStatusLink overlay="/overlay/credits/" />
      <DrawerNotice />
    </template>
    <template #now>
      <p v-if="credits.state === 'loading'">{{ t('app.loading') }}</p>
      <p v-else-if="credits.state === 'failed'" role="alert">{{ t('credits.loadFailed') }}</p>
      <p v-else-if="!list">{{ t('credits.noStream') }}</p>
      <template v-else>
        <p>{{ t(list.endedAt ? 'credits.totalLast' : 'credits.total', { n: list.total }) }}</p>
        <dl class="kinds">
          <div v-for="k in KINDS" :key="k">
            <dt>{{ t(`credits.kinds.${k}`) }}</dt>
            <dd>{{ list[k].length }}</dd>
          </div>
          <div v-if="shoutouts !== undefined">
            <dt>{{ t('appBar.drawer.shoutouts') }}</dt>
            <dd>{{ shoutouts }}</dd>
          </div>
        </dl>
      </template>
      <div class="play">
        <Button :label="t('credits.playEnd')" icon="pi pi-play" :disabled="busy || !list" @click="play('end')" />
        <Button :label="t('credits.playThanks')" severity="secondary" :disabled="busy || !list" @click="play('rolling')" />
      </div>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import { useDrawer } from '../../../src/admin/drawer'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'

const props = defineProps<{
  title: string
  /** `credits: null` before the first stream. */
  credits: { state: 'loading' | 'failed' } | { state: 'ready'; credits: Schemas['Credits'] | null }
}>()
const { t } = useI18n()
const { busy, run, notify } = useHomeDrawer()
// The credits page's order.
const KINDS = ['raids', 'subs', 'bits', 'follows', 'redemptions', 'songs', 'chatters'] as const
const list = computed(() => (props.credits.state === 'ready' ? props.credits.credits : undefined))

const drawer = useDrawer()
const shoutouts = ref<number>()
watch(drawer.current, async (id) => {
  if (id === 'credits') shoutouts.value = await api(client.GET('/api/admin/shoutouts')).then((list) => list.length, () => undefined)
}, { immediate: true })

/** Plays the list once on the credits overlay. */
const play = (mode: Schemas['CreditsMode']) =>
  run(async () => {
    await api(client.POST('/api/admin/credits/play', { body: { mode } }))
    notify(t(mode === 'end' ? 'credits.playingEnd' : 'credits.playingThanks'), false)
  })
</script>

<style scoped>
.kinds {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(7rem, 100%), 1fr));
  gap: 0.5rem;
  margin: 0;
}

.kinds dt {
  color: var(--p-text-muted-color);
}

.kinds dd {
  margin: 0;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.play {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}
</style>
