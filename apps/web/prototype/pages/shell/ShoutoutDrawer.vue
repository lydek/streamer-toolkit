<template>
  <AppDrawer id="shoutouts" :title="title" full-page="/shoutouts">
    <template #actions>
      <ObsStatusLink overlay="/overlay/clip/" />
      <DrawerNotice />
    </template>
    <template #now>
      <h4>{{ t('appBar.drawer.nowPlaying') }}</h4>
      <p v-if="live.clip"><b>{{ t(`shoutouts.state.${live.clip.state}`) }}</b></p>
      <form @submit.prevent="send">
        <label for="so-channel">{{ t('appBar.drawer.shoutouts') }}</label>
        <div class="row">
          <InputText id="so-channel" v-model="channel" :placeholder="t('appBar.drawer.channel')" :aria-label="t('appBar.drawer.channelLabel')" autocomplete="off" :maxlength="limits.twitch.loginMax" required />
          <Button type="submit" :label="t('appBar.drawer.recommend')" :disabled="busy" />
        </div>
      </form>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { api, client } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import type { LiveState } from '../../../src/admin/liveState'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import limits from '../../../src/api/limits.json'

defineProps<{ title: string; live: LiveState }>()
const emit = defineEmits<{ sent: [] }>()
const { t } = useI18n()
const { busy, run, notify } = useHomeDrawer()
const channel = ref('')

const send = () =>
  run(async () => {
    await api(client.POST('/api/admin/shoutouts', { body: { channel: channel.value.trim() } }))
    channel.value = ''
    notify(t('appBar.drawer.recommended'), false)
    emit('sent')
  })
</script>

<style scoped>
h4 {
  margin: 0 0 0.375rem;
}

.row {
  display: flex;
  max-width: 100%;
  gap: 0.5rem;
  margin-top: 0.375rem;
}

.row :deep(input) {
  flex: 1;
  min-width: 0;
}
</style>
