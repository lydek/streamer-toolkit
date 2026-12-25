<template>
  <AppDrawer id="shoutouts" :title="title" full-page="/shoutouts">
    <template #actions>
      <ObsStatusLink overlay="/overlay/clip/" />
      <DrawerNotice />
    </template>
    <template #now>
      <p v-if="live.clip"><b>{{ t(`shoutouts.state.${live.clip.state}`) }}</b></p>
      <form @submit.prevent="send">
        <InputText v-model="channel" v-filled :placeholder="t('shoutouts.soHint')" :aria-label="t('shoutouts.soChannel')" autocomplete="off" required />
        <Button type="submit" :label="clipOnly ? t('shoutouts.clipOnly') : t('shoutouts.send')" :disabled="busy" />
      </form>
      <!-- Its full page, linked below, can add the permission. -->
      <p v-if="clipOnly" class="muted">{{ t('shoutouts.noScope') }}</p>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDrawer from './AppDrawer.vue'
import DrawerNotice from './DrawerNotice.vue'
import { useHomeDrawer } from './homeDrawer'
import type { LiveState } from './liveState'
import ObsStatusLink from './ObsStatusLink.vue'
import { keepFocusWhile } from './page'
import { clipOnly, recommend } from './recommend'
import { vFilled } from './validity'

defineProps<{ title: string; live: LiveState }>()
const { t } = useI18n()
const { busy, run, notify } = useHomeDrawer()
keepFocusWhile(() => busy.value)
const channel = ref('')

const send = () =>
  run(async () => {
    const sent = channel.value
    const said = await recommend(sent, t)
    // Twitch takes a moment: what was typed meanwhile is the next channel.
    if (channel.value === sent) channel.value = ''
    // The drawer has one line for all of it.
    notify(said.map((s) => s.text).join(' '), said.some((s) => s.error))
  })
</script>

<style scoped>
form {
  display: flex;
  gap: 0.5rem;
  max-width: 100%;
}

form :deep(input) {
  flex: 1;
  min-width: 0;
}

.muted {
  color: var(--p-text-muted-color);
}
</style>
