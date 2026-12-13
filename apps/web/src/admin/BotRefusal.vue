<template>
  <!-- Why Twitch refused the bot account's last message, until one goes out (設定 › 連線, 聊天指令). -->
  <p class="banner error" role="alert" data-bot-refused>
    <i class="pi pi-times-circle" aria-hidden="true"></i>
    <span>{{ t('bot.account.refused', { reason }) }}{{ fixable ? t('bot.account.makeMod') : '' }}</span>
    <Button v-if="fixable" :label="t('bot.account.copyMod')" icon="pi pi-copy" text size="small" @click="copy" />
    <slot />
  </p>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed } from 'vue'
import { useI18n } from 'vue-i18n'
import type { Schemas } from './api'
import { errorToast, successToast } from './toasts'

const props = defineProps<{ refusal: Schemas['BotRefusal']; login: string }>()

/** Refusals a moderator is not subject to. */
const MOD_FIXES: Schemas['RefusalReason'][] = ['followers_only', 'subscribers_only', 'emote_only', 'slow_mode', 'verification', 'not_permitted']

const { t } = useI18n()
const toast = useToast()
const fixable = computed(() => MOD_FIXES.includes(props.refusal.reason))
// A reason the toolkit does not know keeps Twitch's own words.
const reason = computed(() =>
  props.refusal.reason === 'other' && props.refusal.message
    ? props.refusal.message
    : t(`bot.account.reasons.${props.refusal.reason}`),
)

async function copy() {
  try {
    await navigator.clipboard.writeText(`/mod ${props.login}`)
    toast.add(successToast(t('bot.account.copied')))
  } catch {
    toast.add(errorToast(t('chat.copyFailed')))
  }
}
</script>
