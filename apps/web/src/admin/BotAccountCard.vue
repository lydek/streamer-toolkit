<template>
  <!-- A second Twitch account for the bot to speak with (設定 › 連線). -->
  <section ref="card" class="card conn-card" aria-labelledby="bot-account">
    <div class="card-head">
      <span class="badge-icon kind-icon" aria-hidden="true"><i class="pi pi-reply"></i></span>
      <div class="card-title">
        <h2 id="bot-account" tabindex="-1">{{ t('settings.bot.title') }}</h2>
        <span v-if="overview" class="sub">
          <span class="dot" :class="DOTS[shown]" aria-hidden="true"></span>
          {{ t(`settings.bot.${shown}`, { login: bot?.state === 'signed_in' ? bot.login : '' }) }}
        </span>
      </div>
      <span class="push head-actions">
        <Button v-if="shown === 'out'" data-bot :disabled="busy || signedOut" :label="t('settings.bot.login')" icon="pi pi-sign-in" severity="secondary" @click="act('login')" />
        <Button v-if="shown === 'expired'" data-bot :disabled="busy || signedOut" :label="t('settings.bot.relogin')" icon="pi pi-sign-in" @click="act('login')" />
        <Button v-if="shown === 'in' || shown === 'expired'" data-bot :label="t('settings.bot.logout')" icon="pi pi-sign-out" severity="secondary" :disabled="busy" @click="askLogout" />
      </span>
    </div>

    <div v-if="bot?.state === 'pending'" class="pending">
      <i18n-t id="bot-how" keypath="settings.bot.how" tag="p" scope="global">
        <!-- Not a link: the default browser is usually signed in as the broadcaster. -->
        <template #url><b class="copyable" translate="no">{{ bot.verification_uri }}</b></template>
      </i18n-t>
      <template v-if="left">
        <p id="bot-code" class="code copyable" translate="no">{{ bot.user_code }}</p>
        <p class="muted">{{ t('settings.bot.left', { time: left }) }}</p>
      </template>
      <p v-else class="lapsed" role="alert">
        {{ t('settings.bot.lapsed') }}
        <Button data-bot :disabled="busy || signedOut" :label="t('settings.bot.again')" text @click="act('login')" />
      </p>
      <div class="actions">
        <template v-if="left">
          <Button data-copy-url :label="t('settings.bot.copyUrl')" icon="pi pi-link" aria-describedby="bot-how bot-code" @click="copy(bot.verification_uri, 'settings.bot.urlCopied')" />
          <Button :label="t('settings.bot.copyCode')" icon="pi pi-copy" severity="secondary" @click="copy(bot.user_code, 'settings.bot.codeCopied')" />
        </template>
        <Button data-bot :label="t('settings.bot.cancel')" text :disabled="busy" @click="act('cancel')" />
      </div>
    </div>

    <p v-if="error" role="alert" class="banner error"><i class="pi pi-times-circle" aria-hidden="true"></i><span>{{ errorMessage(error) }}</span></p>

    <BotRefusal v-if="bot?.state === 'signed_in' && bot.refusal" :refusal="bot.refusal" :login="bot.login">
      <RouterLink to="/commands">{{ t('bot.account.commands') }}</RouterLink>
    </BotRefusal>

    <p class="help">{{ t('settings.bot.help') }}</p>
    <ConfirmDialog ref="confirm" danger />
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { RouterLink } from 'vue-router'
import { errorMessage } from '../i18n'
import { type Schemas, api, client } from './api'
import BotRefusal from './BotRefusal.vue'
import ConfirmDialog from './ConfirmDialog.vue'
import { keepFocus } from './page'
import { errorToast, successToast } from './toasts'
import { formatMinSec } from '../clock'

// `run` is the parent's action runner: it sets `busy`, refreshes `overview` afterwards and reports failures.
const props = defineProps<{
  overview?: Schemas['Overview']
  busy: boolean
  run: (action: () => Promise<unknown>) => Promise<void>
}>()

const DOTS = { out: 'dot-muted', pending: 'dot-yellow', in: 'dot-green', expired: 'dot-yellow' } as const
const SHOWN = { signed_out: 'out', pending: 'pending', signed_in: 'in', expired: 'expired' } as const

const { t } = useI18n()
const toast = useToast()
const card = ref<HTMLElement>()
const bot = computed(() => props.overview?.bot_account)
const shown = computed(() => SHOWN[bot.value?.state ?? 'signed_out'])
const error = computed(() => (bot.value && bot.value.state !== 'pending' ? bot.value.error : undefined))
// The bot signs in beside the broadcaster, never instead of them.
const signedOut = computed(() => props.overview?.status.state !== 'signed_in')

// The code's countdown, ticking only while one shows.
const now = ref(Date.now())
let timer: number | undefined
watch(
  () => bot.value?.state === 'pending',
  (pending) => {
    window.clearInterval(timer)
    now.value = Date.now()
    if (pending) timer = window.setInterval(() => (now.value = Date.now()), 1000)
  },
  { immediate: true },
)
onBeforeUnmount(() => window.clearInterval(timer))
/** `m:ss` until the code stops working; `''` once it has. */
const left = computed(() => {
  if (bot.value?.state !== 'pending') return ''
  const s = Math.max(0, Math.ceil((bot.value.expires_at_ms - now.value) / 1000))
  return s ? formatMinSec(s) : ''
})

// Each action replaces the control it was started from: the copy button, or the card's first action, takes focus.
async function act(action: 'login' | 'cancel' | 'logout') {
  await props.run(() => api(client.POST(`/api/admin/twitch/bot/${action}`)))
  await keepFocus(() => card.value?.querySelector<HTMLElement>('[data-copy-url]') ?? card.value?.querySelector<HTMLElement>('[data-bot]'))
}

const confirm = ref<InstanceType<typeof ConfirmDialog>>()
const askLogout = () =>
  confirm.value?.ask({ title: t('settings.bot.logoutTitle'), text: t('settings.bot.logoutText'), ok: t('settings.bot.logout'), then: () => void act('logout') })

async function copy(text: string, done: string) {
  try {
    await navigator.clipboard.writeText(text)
    toast.add(successToast(t(done)))
  } catch {
    toast.add(errorToast(t('chat.copyFailed')))
  }
}
</script>

<style scoped src="./settingsCard.css"></style>

<style scoped>
/* Contains the bottom margin of the last paragraph; it would otherwise leave the card and its text touch the edge. */
.card {
  display: flow-root;
}

.head-actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.pending {
  padding: 0 1.25rem 1rem;
}

.pending p {
  margin: 0 0 0.5rem;
}

.code {
  font-size: 2rem;
  font-weight: 600;
  letter-spacing: 0.1em;
}

.muted {
  color: var(--p-text-muted-color);
}

.lapsed {
  color: var(--p-red-400);
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  margin-top: 0.75rem;
}

.banner {
  margin: 0 1.25rem 1rem;
}

.help {
  margin: 0 1.25rem 1.25rem;
}
</style>
