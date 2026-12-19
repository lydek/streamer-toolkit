<template>
  <AppDrawer id="chat" :title="title" full-page="/chat">
    <template #actions>
      <ObsStatusLink overlay="/overlay/chat/" />
    </template>
    <template #now>
      <ChatNow v-model:log="log" :broadcaster-id="broadcasterId" :disconnected="disconnected" />
    </template>
    <template #after>
      <form data-fields @submit.prevent="sendChat()">
        <p>{{ t('simulate.hint') }}</p>
        <label for="sim-user">{{ t('simulate.userName') }}</label>
        <InputText id="sim-user" v-model="simUser" autocomplete="off" :maxlength="limits.simulate.nameMax" />
        <label for="sim-text">{{ t('simulate.text') }}</label>
        <InputText id="sim-text" v-model="simText" v-filled autocomplete="off" :maxlength="limits.chat.messageMax" required />
        <Button type="submit" :label="t('simulate.send')" icon="pi pi-send" :disabled="busy" />
        <!-- The message, then lines from other viewers one after another, to see a busy chat. -->
        <Button :label="t('simulate.burst')" icon="pi pi-comments" severity="secondary" :disabled="busy" @click="filled($event) && sendChat(BURST)" />
      </form>
      <DrawerNotice />
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import limits from '../../../src/api/limits.json'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import type { ChatLog } from '../../../src/admin/chatLog'
import ChatNow from '../../../src/admin/ChatNow.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import { BURST, simulateChat } from '../../../src/admin/simulate'
import { filled, vFilled } from '../../../src/admin/validity'

defineProps<{ title: string; broadcasterId?: string; disconnected: boolean }>()
// Kept by the home page, so messages keep arriving while the drawer is closed.
const log = defineModel<ChatLog>('log', { required: true })
const { t } = useI18n()
const { busy, run, notify } = useHomeDrawer()
const simUser = ref('')
const simText = ref('')

const sendChat = (count = 1) =>
  run(async () => {
    // One message keeps the plain request; 連送 adds how many.
    await simulateChat({ userName: simUser.value, text: simText.value, ...(count > 1 ? { count } : {}) })
    simText.value = ''
    notify(t('simulate.sent'), false)
  })
</script>
