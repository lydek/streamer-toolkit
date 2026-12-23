<template>
  <!-- Sending as the streamer (user:write:chat), in the docked chat and on the chat log page. Without the scope the
       box stays, disabled, beside a button that asks for it; signed out, it waits for a sign-in. -->
  <div class="composer" data-fields>
    <slot />
    <InputText
      ref="input"
      v-model="text" v-filled
      class="grow"
      :maxlength="limits.chat.messageMax"
      :disabled="!signedIn || needsScope"
      :placeholder="t(!signedIn ? 'dock.signInFirst' : needsScope ? 'dock.needsScope' : label ? 'dock.sendPlaceholder' : 'dock.sendShort')"
      :aria-label="t('dock.sendInChat')"
      @keydown.enter.prevent="filled($event) && send()"
    />
    <Button v-if="needsScope" :label="t('dock.grant')" @click="grant" />
    <Button
      v-else
      :label="label"
      :icon="label ? undefined : 'pi pi-send'"
      :disabled="!signedIn || busy"
      :aria-label="label ?? t('dock.send')"
      @click="filled($event) && send()"
    />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import limits from '../../../src/api/limits.json'
import { errorMessage } from '../../../src/i18n'
import { ApiError, api, client } from '../../../src/admin/api'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { twitchOverview } from '../../../src/admin/status'
import { requestScopes } from '../../../src/admin/scopes'
import { filled, vFilled } from '../../../src/admin/validity'
import { SCOPES } from '../../../src/admin/twitch'

// The send button's text; without it the button shows only the send icon.
const props = defineProps<{ label?: string; replyTo?: string }>()

const { t } = useI18n()
const toast = useToast()
const router = useRouter()
const text = ref('')
const input = ref<{ $el: HTMLElement }>()
// 回覆 on a line starts the message with that name.
watch(
  () => props.replyTo,
  async (to) => {
    if (!to) return
    text.value = `${to} ${text.value.replace(/^@\S+ /, '')}`
    await nextTick()
    input.value?.$el.focus()
  },
)
const busy = ref(false)
const signedIn = computed(() => twitchOverview.value?.status.state === 'signed_in')
const needsScope = computed(() => signedIn.value && !twitchOverview.value?.scopes?.includes(SCOPES.chatWrite))

const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))

async function send() {
  const message = text.value.trim()
  if (!message || busy.value) return
  busy.value = true
  try {
    await api(client.POST('/api/admin/chat/send', { body: { text: message } }))
    // What was typed while it was on its way stays.
    if (text.value.trim() === message) text.value = ''
    if (props.label) toast.add(successToast(t('dock.sent')))
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

async function grant() {
  try {
    await requestScopes([SCOPES.chatWrite], router)
  } catch (e) {
    report(e)
  }
}
</script>

<style scoped>
.composer {
  position: relative;
  display: flex;
  gap: 0.375rem;
  align-items: center;
}

.grow {
  flex: 1;
  min-width: 0;
}
</style>
