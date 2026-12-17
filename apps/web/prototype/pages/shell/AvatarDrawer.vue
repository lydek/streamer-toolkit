<template>
  <AppDrawer id="avatar" :title="title" full-page="/avatar">
    <template #actions>
      <DrawerNotice />
    </template>
    <template #now>
      <h4>{{ t('appBar.drawer.expressions') }}</h4>
      <div class="board">
        <Button
          v-for="face in FACES"
          :key="face"
          :label="t(`appBar.expressions.${face}`)"
          :aria-pressed="live.avatar?.expression === face"
          :severity="live.avatar?.expression === face ? undefined : 'secondary'"
          size="small"
          :disabled="!live.avatar?.connected"
          @click="express(face)"
        />
      </div>
      <h4>{{ t('appBar.drawer.interactions') }}</h4>
      <div class="board">
        <Button v-for="i in interactions.slice(0, DRAWER_ROWS)" :key="i.id ?? i.name" :label="i.name" severity="secondary" size="small" :disabled="!live.avatar?.connected" @click="test(i)" />
        <Button v-if="running" :label="t('appBar.drawer.stop')" icon="pi pi-stop-circle" severity="danger" size="small" @click="stop" />
      </div>
      <DrawerMore :total="interactions.length" to="/avatar" />
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { onBeforeUnmount, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import { DRAWER_ROWS, useDrawer } from '../../../src/admin/drawer'
import DrawerMore from '../../../src/admin/DrawerMore.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import type { LiveState } from '../../../src/admin/liveState'

const FACES = ['joy', 'angry', 'sorrow', 'fun', 'surprised', 'neutral'] as const
defineProps<{ title: string; live: LiveState }>()
const { t } = useI18n()
const { notify, failed } = useHomeDrawer()
const drawer = useDrawer()
const interactions = shallowRef<Schemas['InteractionBody'][]>([])
// The timed interaction still running, by its key.
const running = ref<string | null>()
let timer: number | undefined
onBeforeUnmount(() => window.clearTimeout(timer))
async function stop() {
  await api(client.POST('/api/admin/avatar/interactions/stop', { body: { key: running.value! } })).then(() => (running.value = null), failed)
}
watch(drawer.current, async (id) => {
  if (id === 'avatar') interactions.value = await api(client.GET('/api/admin/avatar/interactions')).catch((e) => (failed(e), []))
}, { immediate: true })

async function express(expression: Schemas['Expression']) {
  try {
    await api(client.PUT('/api/admin/vtuber-plus/expression', { body: { expression } }))
    const name = t(`appBar.expressions.${expression}`)
    notify(expression === 'neutral' ? t('appBar.drawer.expressionReset') : t('appBar.drawer.expressed', { name }), false)
  } catch (e) {
    failed(e)
  }
}
async function test(i: Schemas['InteractionBody']) {
  try {
    await api(client.POST('/api/admin/avatar/interactions/test', { body: { steps: i.steps, id: i.id } }))
    // A timed one can be stopped while it runs.
    const seconds = Math.max(0, ...i.steps.map((s) => ('amount' in s && s.amount.mode === 'for_seconds' ? s.amount.seconds : 0)))
    if (!seconds) return notify(t('appBar.drawer.sent', { name: i.name }), false)
    notify(t('appBar.drawer.sentTimed', { name: i.name, seconds }), false)
    window.clearTimeout(timer)
    running.value = i.id
    timer = window.setTimeout(() => (running.value = null), seconds * 1000)
  } catch (e) {
    failed(e)
  }
}
</script>

<style scoped>
h4 {
  margin: 0 0 0.5rem;
}

.board {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
}
</style>
