<template>
  <AppDrawer id="avatar" :title="title" full-page="/avatar">
    <template #actions>
      <DrawerNotice />
    </template>
    <template #now>
      <!-- Why every button is greyed. -->
      <p v-if="!live.avatar?.connected" ref="offline" tabindex="-1">{{ t('app.labelled', { label: t('avatar.apps.vtuberPlus'), value: t('avatar.notConnected') }) }}</p>
      <h3>{{ t('avatar.faces') }}</h3>
      <div class="board">
        <Button
          v-for="face in FACES"
          :key="face"
          :label="t(`avatar.face.${face}`)"
          :aria-pressed="live.avatar?.expression === face"
          :severity="live.avatar?.expression === face ? undefined : 'secondary'"
          size="small"
          :disabled="!live.avatar?.connected"
          @click="express(face)"
        />
      </div>
      <h3 ref="heading" tabindex="-1">{{ t('avatar.interactions') }}</h3>
      <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>
      <p v-else-if="!interactions">{{ t('app.loading') }}</p>
      <p v-else-if="!interactions.length" class="muted">{{ t('avatar.noInteractions') }}</p>
      <template v-else>
        <div class="board">
          <Button v-for="i in interactions.slice(0, DRAWER_ROWS)" :key="i.id" :label="i.name" severity="secondary" size="small" :disabled="!live.avatar?.connected" @click="send(i)" />
        </div>
        <DrawerMore :total="interactions.length" to="/avatar" />
      </template>
      <!-- A timed one, whatever started it: also one past the first rows, or tested on its page before it is saved. -->
      <Button v-if="live.avatar?.running" :label="stopLabel" icon="pi pi-stop-circle" severity="danger" size="small" class="stop" @click="stop(live.avatar.running)" />
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { computed, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import AppDrawer from './AppDrawer.vue'
import { FACES, runSeconds } from './avatarSteps'
import { DRAWER_ROWS, useDrawer } from './drawer'
import DrawerMore from './DrawerMore.vue'
import DrawerNotice from './DrawerNotice.vue'
import { useHomeDrawer } from './homeDrawer'
import { latestOnly } from './latest'
import type { LiveState } from './liveState'
import { keepFocus } from './page'

type Interaction = Schemas['InteractionBody']

const props = defineProps<{ title: string; live: LiveState }>()
const { t } = useI18n()
const { notify, failed } = useHomeDrawer()
const drawer = useDrawer()
const interactions = shallowRef<Interaction[]>()
const loadFailed = ref('')
const load = latestOnly(
  () => api(client.GET('/api/admin/avatar/interactions')),
  (list) => {
    interactions.value = list
    loadFailed.value = ''
  },
  (e) => (loadFailed.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)),
)
watch(drawer.current, (id) => id === 'avatar' && void load(), { immediate: true })

const stopLabel = computed(() => {
  const name = interactions.value?.find((i) => i.id === props.live.avatar?.running)?.name
  return name ? t('avatar.stopLabel', { name }) : t('avatar.stop')
})

async function express(expression: Schemas['Expression']) {
  try {
    await api(client.PUT('/api/admin/vtuber-plus/expression', { body: { expression } }))
    notify(expression === 'neutral' ? t('avatar.faceReset') : t('avatar.faceSent', { face: t(`avatar.face.${expression}`) }), false)
  } catch (e) {
    failed(e)
  }
}

async function send(i: Interaction) {
  try {
    await api(client.POST('/api/admin/avatar/interactions/test', { body: { steps: i.steps, id: i.id } }))
    const n = runSeconds(i.steps)
    notify(n ? t('avatar.sentFor', { name: i.name, n }) : t('avatar.sent', { name: i.name }), false)
  } catch (e) {
    failed(e)
  }
}

const stop = (key: string) => api(client.POST('/api/admin/avatar/interactions/stop', { body: { key } })).catch(failed)
// Its button goes with `avatar.status`, once it was stopped or is over.
const heading = ref<HTMLElement>()
watch(
  () => props.live.avatar?.running,
  (running) => {
    if (!running && document.activeElement?.matches('.stop')) void keepFocus(() => heading.value)
  },
)
// The others are greyed when VTuber Plus goes away: on to the line that says so.
const offline = ref<HTMLElement>()
watch(
  () => !!props.live.avatar?.connected,
  (on) => {
    if (!on && document.activeElement?.matches('.board button')) void keepFocus(() => offline.value)
  },
)
</script>

<style scoped>
h3 {
  margin: 0.75rem 0 0.375rem;
  font-size: 0.9375rem;
}

.board {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.board :deep(.p-button-label) {
  overflow-wrap: anywhere;
}

.stop {
  margin-top: 0.75rem;
}

.muted {
  color: var(--p-text-muted-color);
}
</style>
