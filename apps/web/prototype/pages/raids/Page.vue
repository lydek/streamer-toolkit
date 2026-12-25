<template>
  <!-- 揪團: start or cancel a raid on Twitch, optionally saying the saved message in chat once it is on; the followed
       channels that are live (without the ones raided lately) fill in the channel, one by one or at random. -->
  <FullPage :status="t('raids.summary')">
    <div class="raids">
      <!-- The page header asks for the feature's permissions (features.ts); the chat permission only this page needs is asked here. -->
      <p v-if="missing.length" class="grant">
        <span>{{ t('raids.needScopes', { scopes: formatList(missing) }) }}</span>
        <Button :label="t('raids.grant')" icon="pi pi-lock" severity="secondary" size="small" @click="grant" />
      </p>
      <div class="split">
        <FormPanel :heading="t('raids.to')" data-fields>
          <FormRow :label="t('raids.channel')" input-id="raid-channel">
            <InputText
              id="raid-channel"
              v-model="channel" v-filled
              :maxlength="CHANNEL_MAX"
              :placeholder="t('raids.channelHint')"
              @keydown.enter.prevent="filled($event) && start()"
            />
          </FormRow>
          <FormRow :label="t('raids.before')" label-id="raid-before">
            <div class="checks" role="group" aria-labelledby="raid-before">
              <span class="check">
                <Checkbox v-model="withCredits" input-id="raid-credits" binary :disabled="!creditsInObs" />
                <label for="raid-credits">{{ t('raids.beforeItems.credits') }}</label>
              </span>
              <span v-if="!creditsInObs" class="muted hint">{{ t('raids.creditsNotInObs') }}</span>
              <span class="check">
                <Checkbox v-model="announce" input-id="raid-announce" binary :disabled="!canChat" />
                <label for="raid-announce">{{ t('raids.beforeItems.announce') }}</label>
              </span>
            </div>
            <!-- {頻道} comes from its chip, so a message typed afresh needs no braces typed by hand. -->
            <VarInput
              v-if="settings"
              v-model="settings.message"
              class="message"
              :chips="['頻道']"
              :maxlength="limits.chat.messageMax"
              :disabled="!canChat || !announce"
              :aria-label="t('raids.message')"
              aria-describedby="raid-message-hint"
              @commit="save"
            />
            <template #hint><span id="raid-message-hint">{{ t('raids.messageHint') }}</span></template>
          </FormRow>
          <p v-if="waiting" class="waiting">{{ t('raids.waiting', { name: waiting.channel }) }}</p>
          <template #foot>
            <Button
              :label="t('raids.cancel')"
              text
              :disabled="waiting ? !!waiting.starting : !canRaid || busy"
              @click="cancel"
            />
            <Button :label="t('raids.start')" icon="pi pi-send" :disabled="!canRaid || busy || !!waiting" @click="filled($event) && start()" />
          </template>
        </FormPanel>
        <section class="tbl-wrap" aria-labelledby="raid-random">
          <ShownList head-class="tbl-top" :items="live?.channels ?? []" :label="t('raids.search')" :text="(c) => `${c.display_name} ${c.category ?? ''}`">
          <template #head>
            <h3 id="raid-random" class="tbl-head">{{ t('raids.random') }}</h3>
          </template>
          <template #action>
            <Button :label="t('raids.pick')" icon="pi pi-sync" severity="secondary" :disabled="!canFollow || drawing" @click="pick" />
          </template>
          <template #default="{ items }">
          <ul v-if="live?.channels.length" class="live">
            <li v-for="c in items" :key="c.id">
              <span>
                <b>{{ c.display_name }}</b>
                <span class="muted"> · {{ c.category ? t('raids.liveLine', { category: c.category, n: c.viewers }) : t('raids.viewers', { n: c.viewers }) }}</span>
              </span>
              <Button :label="t('raids.choose')" text size="small" @click="choose(c)" />
            </li>
          </ul>
          <div v-else-if="emptyText" class="empty"><i class="pi pi-send" aria-hidden="true"></i><b>{{ emptyText }}</b></div>
          </template>
          </ShownList>
          <div v-if="settings" class="exclude">
            <label for="raid-exclude">{{ t('raids.exclude') }}</label>
            <span class="unit-field">
              <NumberBox
                v-model="settings.exclude_days"
                input-id="raid-exclude"
                :min="0"
                :max="limits.raids.excludeDaysMax"
                :max-fraction-digits="0"
                :use-grouping="false"
                @blur="saveExclude"
              />
              <span>{{ t('raids.days') }}</span>
            </span>
          </div>
        </section>
      </div>
      <p class="note">{{ t('raids.scopes') }}</p>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import { changedSince } from '../../../src/admin/changedSince'
import limits from '../../../src/api/limits.json'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import VarInput from '../template-editor/VarInput.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import NumberBox from '../../../src/admin/NumberBox.vue'
import ShownList from '../../../src/admin/ShownList.vue'
import { rollSeconds } from '../../../src/overlay/credits/roll'
import { errorToast, infoToast, successToast, warnToast } from '../../../src/admin/toasts'
import { twitchOverview } from '../../../src/admin/status'
import { obsPresence, useObsSources } from '../../../src/admin/obsSources'
import { cancelWait, markStops, waitThen, waiting } from '../../../src/admin/raidAfterCredits'
import { requestScopes } from '../../../src/admin/scopes'
import { filled, vFilled } from '../../../src/admin/validity'
import { SCOPES } from '../../../src/admin/twitch'
import { formatList } from '../../../src/format'
import { latestOnly } from '../../../src/admin/latest'

// A login, plus an optional `@`.
const CHANNEL_MAX = limits.twitch.loginMax + 1

const { t } = useI18n()
const router = useRouter()
const toast = useToast()
const channel = ref('')
const announce = ref(true)
const withCredits = ref(false)
const obsSources = useObsSources()
/** 片尾名單 only plays where the credits overlay is in OBS; otherwise the raid starts straight away. */
const creditsInObs = computed(() => ['in', 'duplicate'].includes(obsPresence('/overlay/credits/', obsSources.value).kind))
const busy = ref(false)
const settings = ref<Schemas['RaidSettings']>()
const live = ref<Schemas['LiveChannels']>()
const liveFailed = ref('')
const drawing = ref(false)

const granted = computed(() => new Set(twitchOverview.value?.scopes ?? []))
const signedIn = computed(() => twitchOverview.value?.status.state === 'signed_in')
const canRaid = computed(() => signedIn.value && granted.value.has(SCOPES.raids))
const canChat = computed(() => signedIn.value && granted.value.has(SCOPES.chatWrite))
const canFollow = computed(() => signedIn.value && granted.value.has(SCOPES.follows))
const missing = computed(() => (signedIn.value && !granted.value.has(SCOPES.chatWrite) ? [SCOPES.chatWrite] : []))
/** What the list says when it lists nobody; empty while it loads. */
const emptyText = computed(() => {
  if (!canFollow.value) return t('raids.followsNeeded')
  if (liveFailed.value) return liveFailed.value
  if (!live.value) return ''
  return live.value.excluded ? t('raids.allExcluded', { n: live.value.excluded }) : t('raids.noneLive')
})

const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))

async function load() {
  settings.value = await api(client.GET('/api/admin/raids/settings'))
}

/** The last save; each one waits for it, so they reach the Host in order. */
let saving = Promise.resolve(true)

/** Saves the settings, after any save still running; a refusal says why and puts back what is saved. */
function save() {
  // Also after one that threw, or no later save would run.
  saving = saving.then(saveNow, saveNow)
  return saving
}

async function saveNow() {
  if (!settings.value) return false
  const sent = JSON.stringify(settings.value)
  try {
    const saved = await api(client.PUT('/api/admin/raids/settings', { body: settings.value }))
    // Changed while it was saving: that stays, and its own save follows.
    if (JSON.stringify(settings.value) === sent) settings.value = saved
    return true
  } catch (e) {
    report(e)
    const now = await api(client.GET('/api/admin/raids/settings')).catch(() => undefined)
    // What was changed since stays too; the rest shows what is saved.
    if (now) settings.value = { ...now, ...changedSince(JSON.parse(sent) as typeof now, settings.value) }
    return false
  }
}

/** The followed channels that are live now, without the ones raided lately. */
const readLive = latestOnly(
  () => api(client.GET('/api/admin/raids/live')),
  (now) => {
    live.value = now
    liveFailed.value = ''
  },
  (e) => {
    live.value = undefined
    liveFailed.value = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
  },
)
async function loadLive() {
  if (canFollow.value) await readLive()
}

async function saveExclude() {
  if (await save()) await loadLive()
}

function choose(c: Schemas['LiveChannel']) {
  channel.value = c.login
}

/** Reads the list again and fills in one of them at random. */
async function pick() {
  drawing.value = true
  try {
    await loadLive()
    const list = live.value?.channels ?? []
    const c = list[Math.floor(Math.random() * list.length)]
    if (!c) return
    choose(c)
    toast.add(successToast(t('raids.picked', { name: c.display_name })))
  } finally {
    drawing.value = false
  }
}

/** Starts the raid on Twitch; a refusal says why. */
async function raid(target: string, announcing: boolean) {
  try {
    const started = await api(client.POST('/api/admin/raids', { body: { channel: target, announce: announcing } }))
    toast.add(infoToast(t('raids.started')))
    if (started.announce_error)
      toast.add(warnToast(t('raids.announceFailed', { reason: errorMessage(started.announce_error) })))
  } catch (e) {
    report(e)
  }
}

async function start() {
  if (!canRaid.value || busy.value || waiting.value || !channel.value.trim()) return
  busy.value = true
  try {
    const target = channel.value.trim()
    // An empty message says nothing in chat, so the raid starts without announcing.
    const announcing = canChat.value && announce.value && !!settings.value?.message.trim()
    // The Host posts the saved message, so the one on screen is saved first; a failed save starts no raid.
    if (announcing && !(await save())) return
    if (withCredits.value && creditsInObs.value) {
      // 片尾名單 rolls first; the raid starts once it has rolled, unless canceled or stopped meanwhile.
      const canceled = () => toast.add(successToast(t('raids.waitCanceled')))
      const stoppedSince = markStops()
      const played = await api(client.POST('/api/admin/credits/play', { body: { mode: 'end' } }))
      if (stoppedSince()) {
        canceled()
        return
      }
      const seconds = rollSeconds(played)
      if (waitThen(target, seconds * 1000, () => raid(target, announcing), canceled))
        toast.add(successToast(t('raids.afterCredits', { s: Math.round(seconds) })))
      return
    }
    await raid(target, announcing)
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

async function cancel() {
  if (waiting.value) {
    if (cancelWait()) toast.add(successToast(t('raids.waitCanceled')))
    return
  }
  if (!canRaid.value || busy.value) return
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/raids'))
    toast.add(infoToast(t('raids.canceled')))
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
void loadLive()
</script>

<style scoped>
.grant {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  margin: 0 0 1rem;
}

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
}

.muted {
  color: var(--p-text-muted-color);
}

.hint {
  font-size: 0.875rem;
}

.exclude {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  justify-content: space-between;
  padding: 0.75rem;
}

/* Phones: the number sits under its label, as the old file. */
@media (max-width: 600px) {
  .exclude {
    flex-direction: column;
    align-items: flex-start;
  }
}

.split {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  align-items: start;
}

/* Side by side as the old prototype: a wide window and a wide enough page. */
@media (min-width: 1101px) {
  @container view (min-width: 64.02rem) {
    .split {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      align-items: stretch;
    }
  }
}

.split .tbl-wrap {
  margin-top: 0;
}

.checks {
  display: flex;
  flex-direction: column;
  align-items: flex-start;
  gap: 0.5rem;
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

/* VarInput gives its class to the input inside it. */
:deep(.message) {
  margin-top: 0.5rem;
}

.note {
  margin: 0.75rem 0 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* The old file's rows stack by the window's width. */
@media (max-width: 900px) {
  :deep(.form-row:not(.end)) {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
