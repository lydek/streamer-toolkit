<template>
  <!-- 揪團: start or cancel a raid on Twitch, optionally saying the saved message in chat first. -->
  <FullPage :status="t('raids.summary')">
    <div class="raids">
      <p v-if="missing.length" class="grant">
        <span>{{ t('raids.needScopes', { scopes: missing.join('、') }) }}</span>
        <Button :label="t('raids.grant')" icon="pi pi-lock" severity="secondary" size="small" @click="grant" />
      </p>
      <div class="split">
        <FormPanel :heading="t('raids.to')">
          <FormRow :label="t('raids.channel')" input-id="raid-channel">
            <InputText
              id="raid-channel"
              v-model="channel"
              :maxlength="CHANNEL_MAX"
              :placeholder="t('raids.channelHint')"
              @keydown.enter.prevent="start"
            />
          </FormRow>
          <FormRow :label="t('raids.before')" label-id="raid-before" top>
            <div class="checks" role="group" aria-labelledby="raid-before">
              <span class="check">
                <!-- 先播片尾名單 waits for the credits overlay (RA-3). -->
                <Checkbox input-id="raid-credits" binary disabled :model-value="false" />
                <label for="raid-credits">{{ t('raids.beforeItems.credits') }}</label>
              </span>
              <span class="check">
                <Checkbox v-model="announce" input-id="raid-announce" binary :disabled="!canChat" />
                <label for="raid-announce">{{ t('raids.beforeItems.announce') }}</label>
              </span>
            </div>
            <InputText
              v-if="settings"
              v-model="settings.message"
              class="message"
              :maxlength="MESSAGE_MAX"
              :disabled="!canChat || !announce"
              :aria-label="t('raids.message')"
              @change="save"
            />
            <template #hint>{{ t('raids.messageHint') }}</template>
          </FormRow>
          <template #foot>
            <Button :label="t('raids.cancel')" severity="secondary" :disabled="!canRaid || busy" @click="cancel" />
            <Button :label="t('raids.start')" icon="pi pi-send" :disabled="!canRaid || busy || !channel.trim()" @click="start" />
          </template>
        </FormPanel>
        <section class="tbl-wrap" aria-labelledby="raid-random">
          <div class="tbl-top">
            <h3 id="raid-random" class="tbl-head">{{ t('raids.random') }}</h3>
            <Button :label="t('raids.pick')" severity="secondary" disabled />
          </div>
          <ul v-if="preview" class="live">
            <li v-for="c in preview.liveChannels" :key="c.login">
              <span><b>{{ c.login }}</b> <span class="muted">· {{ t('raids.liveLine', { category: c.category, n: c.viewers }) }}</span></span>
              <Button :label="t('raids.choose')" text size="small" disabled />
            </li>
          </ul>
          <p :class="preview ? 'note pad' : 'empty-cell'">{{ t('raids.randomHint') }}</p>
        </section>
      </div>
      <p class="note">{{ t('raids.scopes') }}</p>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'primevue/button'
import Checkbox from 'primevue/checkbox'
import InputText from 'primevue/inputtext'
import { useToast } from 'primevue/usetoast'
import { computed, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'
import { errorToast, successToast, twitchOverview } from './home'
import { requestScopes } from './scopes'

const RAID_SCOPE = 'channel:manage:raids'
const CHAT_SCOPE = 'user:write:chat'
// The Host's limits, checked again there (a login is up to 25 characters, plus an optional `@`).
const CHANNEL_MAX = 26
const MESSAGE_MAX = 500

const { t } = useI18n()
const toast = useToast()
const router = useRouter()
const channel = ref('')
const announce = ref(true)
const busy = ref(false)
const settings = ref<Schemas['RaidSettings']>()

const granted = computed(() => new Set(twitchOverview.value?.scopes ?? []))
const signedIn = computed(() => twitchOverview.value?.status.state === 'signed_in')
const canRaid = computed(() => signedIn.value && granted.value.has(RAID_SCOPE))
const canChat = computed(() => signedIn.value && granted.value.has(CHAT_SCOPE))
const missing = computed(() => (signedIn.value ? [RAID_SCOPE, CHAT_SCOPE].filter((s) => !granted.value.has(s)) : []))

const preview = shallowRef<typeof import('./preview/viewers')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/viewers').then((m) => (preview.value = m))

const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))

async function load() {
  settings.value = await api(client.GET('/api/admin/raids/settings'))
}

/** The last save; each one waits for it, so they reach the Host in order. */
let saving = Promise.resolve(true)

/** Saves the settings, after any save still running; a refusal says why and puts back what is saved. */
function save() {
  saving = saving.then(saveNow)
  return saving
}

async function saveNow() {
  if (!settings.value) return false
  try {
    settings.value = await api(client.PUT('/api/admin/raids/settings', { body: settings.value }))
    return true
  } catch (e) {
    report(e)
    await load().catch(() => {})
    return false
  }
}

async function start() {
  if (!canRaid.value || busy.value || !channel.value.trim()) return
  busy.value = true
  try {
    const announcing = canChat.value && announce.value
    // The Host posts the saved message, so the one on screen is saved first; a failed save starts no raid.
    if (announcing && !(await save())) return
    const started = await api(
      client.POST('/api/admin/raids', { body: { channel: channel.value.trim(), announce: announcing } }),
    )
    toast.add(successToast(t('raids.started', { name: started.display_name })))
    if (started.announce_error)
      toast.add({ severity: 'warn', summary: t('raids.announceFailed', { reason: errorMessage(started.announce_error) }), life: 8000 })
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

async function cancel() {
  if (!canRaid.value || busy.value) return
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/raids'))
    toast.add(successToast(t('raids.canceled')))
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

async function grant() {
  try {
    await requestScopes(missing.value, router)
  } catch (e) {
    report(e)
  }
}

load().catch(report)
</script>

<style scoped>
.live {
  margin: 0;
  padding: 0;
  list-style: none;
}

.live li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.25rem 1rem;
  padding: 0.375rem 0.75rem;
  border-top: 1px solid var(--p-content-border-color);
}

.muted {
  color: var(--p-text-muted-color);
}

.pad {
  padding: 0 0.75rem 0.75rem;
}

.raids {
  max-width: 72rem;
}

.grant {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  margin: 0 0 1rem;
}

.split {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
  gap: 1rem;
  align-items: start;
}

.split .tbl-wrap {
  margin-top: 0;
}

.checks {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1.25rem;
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.message {
  width: 100%;
  margin-top: 0.5rem;
}

.note {
  margin: 0.75rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
