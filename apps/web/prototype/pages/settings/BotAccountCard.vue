<template>
  <!-- A second Twitch account for the bot to speak with. Drawn ahead of its backend; the dashed buttons are the
       prototype's stand-ins for what Twitch answers. -->
  <section ref="card" class="card conn-card" aria-labelledby="bot-account">
    <div class="card-head">
      <div class="card-title">
        <h2 id="bot-account">{{ t('settings.bot.title') }}</h2>
        <span class="sub">
          <span class="dot" :class="DOTS[shown]" aria-hidden="true"></span>
          {{ t(`settings.bot.${shown}`) }}
        </span>
      </div>
      <span class="push head-actions">
        <Button v-if="shown === 'out'" data-bot :disabled="signedOut" :label="t('settings.bot.login')" icon="pi pi-sign-in" severity="secondary" @click="go('pending')" />
        <Button v-if="shown === 'expired'" data-bot :disabled="signedOut" :label="t('settings.bot.relogin')" icon="pi pi-sign-in" @click="go('pending')" />
        <Button v-if="shown === 'in' || shown === 'expired'" data-bot :label="t('settings.bot.logout')" icon="pi pi-sign-out" severity="secondary" @click="askLogout" />
      </span>
    </div>

    <div v-if="shown === 'pending'" class="pending">
      <i18n-t id="bot-how" keypath="settings.bot.how" tag="p" scope="global">
        <template #url><b translate="no">https://www.twitch.tv/activate</b></template>
      </i18n-t>
      <template v-if="state !== 'lapsed'">
        <p id="bot-code" class="code" translate="no">{{ CODE }}</p>
        <p class="muted">{{ t('settings.bot.left', { time: '29:41' }) }}</p>
      </template>
      <p v-else class="lapsed" role="alert">
        {{ t('settings.bot.lapsed') }}
        <Button data-bot :disabled="signedOut" :label="t('settings.bot.again')" text @click="go('pending')" />
      </p>
      <div class="actions">
        <template v-if="state !== 'lapsed'">
          <Button
            data-copy-url
            :label="t('settings.bot.copyUrl')"
            icon="pi pi-link"
            aria-describedby="bot-how bot-code"
            @click="copy('https://www.twitch.tv/activate', 'settings.bot.urlCopied')"
          />
          <Button :label="t('settings.bot.copyCode')" icon="pi pi-copy" severity="secondary" @click="copy(CODE, 'settings.bot.codeCopied')" />
        </template>
        <Button data-bot :label="t('settings.bot.cancel')" text @click="cancel" />
      </div>
    </div>

    <p v-if="state === 'same'" role="alert" class="banner error"><i class="pi pi-times-circle" aria-hidden="true"></i><span>{{ t('settings.bot.same') }}</span></p>
    <p v-if="state === 'refused'" role="alert" class="banner error">
      <i class="pi pi-times-circle" aria-hidden="true"></i><span>{{ t('settings.bot.refused') }}</span>
      <Button :label="t('settings.bot.copyMod')" text @click="copy('/mod toolkit_bot_demo', 'settings.bot.modCopied')" />
      <Button data-bot :label="t('settings.bot.commands')" text @click="router.push('/commands')" />
    </p>

    <p class="help">{{ t('settings.bot.help') }}</p>
    <p v-if="demos.length" class="demos">
      <button v-for="d in demos" :key="d" type="button" data-bot class="demo" @click="go(d)">{{ t(`settings.bot.demo.${d}`) }}</button>
    </p>
    <ConfirmDialog ref="confirm" danger />
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import ConfirmDialog from '../../../src/admin/ConfirmDialog.vue'
import { twitchOverview } from '../../../src/admin/status'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { botState as state, relogin, setBot, type BotState } from './bot'

const CODE = 'KRTP-9QXN'
const DOTS = { out: 'dot-muted', pending: 'dot-yellow', in: 'dot-green', expired: 'dot-yellow' } as const

const { t } = useI18n()
const toast = useToast()
const router = useRouter()
const card = ref<HTMLElement>()
// The bot signs in beside the streamer, never instead of them.
const signedOut = computed(() => twitchOverview.value?.status.state !== 'signed_in')

/** What the card's head says; the other states are one of these with a notice. */
const shown = computed(() => {
  const s = state.value
  if (s === 'lapsed') return 'pending'
  if (s === 'refused') return 'in'
  if (s === 'same') return relogin.value ? 'expired' : 'out'
  return s
})
const demos = computed<BotState[]>(() => {
  if (shown.value === 'pending') return ['in', 'same', 'lapsed']
  return shown.value === 'in' ? ['expired', 'refused'] : []
})

// The control used goes away with its state: the copy button, or the card's first action, takes focus.
async function go(next: BotState) {
  setBot(next)
  await nextTick()
  ;(card.value?.querySelector<HTMLElement>('[data-copy-url]') ?? card.value?.querySelector<HTMLElement>('[data-bot]'))?.focus()
}
// Cancelling is not signing out: a sign-in again goes back to needing one.
const cancel = () => go(relogin.value ? 'expired' : 'out')

const confirm = ref<InstanceType<typeof ConfirmDialog>>()
const askLogout = () =>
  confirm.value?.ask({ title: t('settings.bot.logoutTitle'), text: t('settings.bot.logoutText'), ok: t('settings.bot.logout'), then: () => void go('out') })

async function copy(text: string, done: string) {
  try {
    await navigator.clipboard.writeText(text)
    toast.add(successToast(t(done)))
  } catch {
    toast.add(errorToast(t('chat.copyFailed')))
  }
}
</script>

<style scoped src="../../../src/admin/settingsCard.css"></style>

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

.actions,
.demos {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.actions {
  margin-top: 0.75rem;
}

.banner {
  margin: 0 1.25rem 1rem;
}

.help {
  margin: 0 1.25rem 1.25rem;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.demos {
  margin: -0.5rem 1.25rem 1.25rem;
}

.demo {
  padding: 0.25rem 0.625rem;
  border: 1px dashed var(--p-content-border-color);
  border-radius: 6px;
  background: none;
  color: var(--p-text-muted-color);
  font: inherit;
  font-size: 0.8125rem;
  cursor: pointer;
}
</style>
