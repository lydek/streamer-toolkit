<template>
  <!-- Three cards, as the other settings sections: connections first, then performance, then the log. -->
  <div class="stack cards">
    <section class="stack card" aria-labelledby="ts-connections">
      <div class="head">
        <h3 id="ts-connections">{{ t('troubleshoot.connections') }}</h3>
        <Button :label="t('troubleshoot.check')" icon="pi pi-refresh" severity="secondary" :disabled="checking" @click="recheck" />
      </div>
      <p v-if="!conn">{{ t('app.loading') }}</p>
      <dl v-else class="facts">
        <dt>{{ t('troubleshoot.twitchApi') }}</dt>
        <dd>
          <!-- The words beside each dot say the same, so colour is never the only sign. -->
          <span class="dot" :class="conn.twitch_signed_in && conn.twitch_latency_ms != null ? 'ok' : 'bad'" aria-hidden="true"></span>
          {{
            !conn.twitch_signed_in
              ? t('troubleshoot.signedOut')
              : conn.twitch_latency_ms == null
                ? t('troubleshoot.failed')
                : t('troubleshoot.latency', { ms: conn.twitch_latency_ms })
          }}
          <RouterLink v-if="!conn.twitch_signed_in || conn.twitch_latency_ms == null" to="/settings/connections#twitch" class="fix">
            {{ t('troubleshoot.fix') }}
          </RouterLink>
        </dd>
        <!-- How a first-time chatter is told (Twitch's tag over IRC, else this app's own record); signed in only. -->
        <template v-if="conn.twitch_signed_in && twitch">
          <dt>{{ t('troubleshoot.firstChat') }}</dt>
          <dd>{{ t(twitch.irc_connected ? 'troubleshoot.firstChatIrc' : 'troubleshoot.firstChatFallback') }}</dd>
        </template>
        <dt>EventSub</dt>
        <dd>
          <span class="dot" :class="conn.eventsub_connected ? 'ok' : 'bad'" aria-hidden="true"></span>
          {{ t(conn.eventsub_connected ? 'troubleshoot.connected' : 'troubleshoot.disconnected') }}
          <template v-if="conn.eventsub_subscriptions != null">
            · {{ t('troubleshoot.subscriptions', { n: conn.eventsub_subscriptions }) }}
          </template>
          <template v-if="missing.length"> · {{ t('troubleshoot.missing', { names: formatList(missing) }) }}</template>
          <RouterLink v-if="!conn.eventsub_connected" to="/settings/connections#twitch" class="fix">{{ t('troubleshoot.fix') }}</RouterLink>
        </dd>
        <dt>OBS WebSocket</dt>
        <dd>
          <span class="dot" :class="obsUp ? 'ok' : 'warn'" aria-hidden="true"></span>
          {{ t(obsUp ? 'troubleshoot.obsUp' : 'troubleshoot.obsDown', { address }) }}
          <CopyButton v-if="address" :text="address" :name="t('copy.obsAddress')" />
          <RouterLink v-if="!obsUp" to="/settings/connections#obs" class="fix">{{ t('troubleshoot.fix') }}</RouterLink>
        </dd>
      </dl>
    </section>

    <PerformancePanel class="card" />

    <section class="stack card" aria-labelledby="ts-log">
      <div class="head">
        <h3 id="ts-log">{{ t('troubleshoot.log') }}</h3>
        <Select
          v-model="level"
          :options="LEVELS"
          :option-label="(l: string) => t(`troubleshoot.levels.${l}`)"
          :aria-label="t('troubleshoot.level')"
          @update:model-value="loadLog"
        />
      </div>
      <p v-if="!lines">{{ t('app.loading') }}</p>
      <p v-else-if="!lines.length">{{ t('troubleshoot.noLines') }}</p>
      <ol v-else class="plain log copyable">
        <li v-for="(l, i) in lines" :key="i" :data-level="l.level">
          <time :datetime="l.at">{{ formatTime(l.at) }}</time>
          <span class="level">{{ t(`troubleshoot.levelNames.${l.level.toLowerCase()}`) }}</span>
          <span v-if="l.code" class="log-code">
            <code>{{ l.code }}</code>
            <CopyButton :text="`${l.at} ${l.level} ${l.code} ${l.message}`" :name="t('copy.logLine', { code: l.code })" />
          </span>
          <span>{{ l.message }}</span>
        </li>
      </ol>
      <div class="actions">
        <Button :label="t('troubleshoot.openFolder')" icon="pi pi-folder-open" text @click="openFolder" />
        <Button :label="t('troubleshoot.export')" icon="pi pi-download" @click="exportReport" />
      </div>
      <p v-if="notice" role="alert">{{ notice }}</p>
    </section>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { formatList } from '../format'
import { type Schemas, api, client } from './api'
import { errorToast, infoToast, successToast } from './toasts'
import CopyButton from './CopyButton.vue'
import PerformancePanel from './PerformancePanel.vue'
import { latestOnly } from './latest'
import { saveFile } from './save'
import { obsConnected } from './status'

type Level = 'error' | 'warn' | 'info'
const LEVELS: Level[] = ['error', 'warn', 'info']

const { t, locale } = useI18n()
const toast = useToast()
const address = ref('')
const conn = shallowRef<Schemas['Connections']>()
// OBS follows the live state like every other OBS status; the read only covers the time it is unknown.
const obsUp = computed(() => obsConnected.value ?? conn.value?.obs_connected)
// What Twitch did not give this channel, by everyday name: several EventSub types make one kind.
const EVENT_KINDS: [RegExp, string][] = [
  [/^channel\.follow$/, 'follow'],
  [/^channel\.subscri/, 'subscription'],
  [/^channel\.cheer$/, 'cheer'],
  [/^channel\.raid$/, 'raid'],
  [/^channel\.channel_points_/, 'redemption'],
  [/^stream\./, 'stream'],
  [/^channel\.chat\./, 'chat'],
  [/^channel\.poll\./, 'poll'],
  [/^channel\.prediction\./, 'prediction'],
]
const missing = computed(() => [
  ...new Set(
    conn.value?.eventsub_missing.map((type) => {
      const kind = EVENT_KINDS.find(([is]) => is.test(type))?.[1]
      return kind ? t(`troubleshoot.events.${kind}`) : type
    }),
  ),
])
const twitch = shallowRef<Schemas['Overview']>()
const checking = ref(false)
const level = ref<Level>('warn')
const lines = shallowRef<Schemas['LogLine'][]>()
const notice = ref('')
const formatTime = (iso: string) => new Date(iso).toLocaleString(locale.value, { dateStyle: 'short', timeStyle: 'medium', hour12: false })

async function check() {
  checking.value = true
  try {
    // The first-chat source is part of the Twitch overview, and OBS's address of its settings, not of the connection checks.
    const [connections, overview, obs] = await Promise.all([
      api(client.GET('/api/admin/diagnostics/connections')),
      api(client.GET('/api/admin/twitch')).catch(() => undefined),
      api(client.GET('/api/admin/obs')).catch(() => undefined),
    ])
    conn.value = connections
    twitch.value = overview
    if (obs) address.value = `${obs.host}:${obs.port}`
    return true
  } catch {
    // The checks stay as they were; the next one tries again.
    return false
  } finally {
    checking.value = false
  }
}

async function recheck() {
  toast.add((await check()) ? infoToast(t('troubleshoot.checked')) : errorToast(t('home.loadFailed')))
}

// Only the newest read lands: an older level's answer may come last.
const loadLog = latestOnly(
  () => api(client.GET('/api/admin/diagnostics/logs', { params: { query: { level: level.value } } })),
  (read) => (lines.value = read),
  () => (lines.value = []),
)

async function openFolder() {
  notice.value = ''
  try {
    await invoke('open_logs_folder')
    toast.add(successToast(t('troubleshoot.folderOpened')))
  } catch (e) {
    notice.value = errorMessage(String(e))
  }
}

async function exportReport() {
  notice.value = ''
  const d = new Date()
  const stamp = `${d.getFullYear()}${String(d.getMonth() + 1).padStart(2, '0')}${String(d.getDate()).padStart(2, '0')}`
  try {
    const saved = await saveFile(
      `streamer-toolkit-diagnostics-${stamp}.json`,
      { description: 'JSON', mime: 'application/json', extension: '.json' },
      async () => {
        const report = await api(client.GET('/api/admin/diagnostics/report'))
        return new Blob([JSON.stringify(report, null, 2)], { type: 'application/json' })
      },
    )
    if (saved) toast.add(successToast(t('troubleshoot.exported')))
  } catch (e) {
    notice.value = String(e)
  }
}

void check()
void loadLog()
</script>

<style scoped>
.dot {
  display: inline-block;
  width: 0.5rem;
  height: 0.5rem;
  margin-right: 0.375rem;
  border-radius: 50%;
}

.dot.ok {
  background: var(--p-green-400);
}

.dot.warn {
  background: var(--p-yellow-400);
}

.dot.bad {
  background: var(--p-red-400);
}

.cards {
  gap: 1rem;
}

/* The look of the settings cards (SettingsView .conn-card). */
.card {
  align-self: stretch;
  max-width: 52rem;
  padding: 1rem 1.25rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.card :deep(h3) {
  margin: 0;
  font-size: 1rem;
}

/* The heading, and its button or picker at the right. */
.head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
}

.head > :last-child {
  margin-left: auto;
}

/* `.stack` would shrink these to their content. */
.head,
.facts,
.log,
.actions {
  align-self: stretch;
}

.facts {
  display: grid;
  grid-template-columns: minmax(8rem, 12rem) 1fr;
  column-gap: 1.5rem;
  margin: 0;
}

.facts > * {
  margin: 0;
  padding-block: 0.5rem;
  border-top: 1px solid var(--p-surface-800);
}

.facts > :nth-child(-n + 2) {
  border-top: 0;
}

/* The value and its link in the small size. */
.facts dd {
  font-size: 0.875rem;
}

.facts .fix {
  font-weight: 600;
  text-decoration: none;
}

/* A narrow settings column: each name above its value. */
@container panel (max-width: 36rem) {
  .facts {
    grid-template-columns: minmax(0, 1fr);
  }

  .facts dd {
    padding-top: 0;
    border-top: 0;
  }
}

.log {
  margin: 0;
  padding: 0;
  max-height: 20rem;
  overflow-y: auto;
  font-size: 0.875rem;
}

.log li {
  display: grid;
  grid-template-columns: 10rem 3.25rem 12rem minmax(0, 1fr);
  gap: 0.25rem 0.75rem;
  align-items: baseline;
  padding: 0.5rem 0;
  border-top: 1px solid var(--p-surface-800);
}

/* A line without a code: the message takes its place. */
.log .level + span:not(.log-code) {
  grid-column: 3 / -1;
}

.log time {
  color: var(--p-text-muted-color);
}

.log-code {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0 0.25rem;
  min-width: 0;
}

.log .level {
  font-size: 0.75rem;
}

.log code {
  color: var(--p-surface-300);
}

.log li[data-level='ERROR'] .level {
  color: var(--p-red-400);
}

.log li[data-level='WARN'] .level {
  color: var(--p-yellow-400);
}

@container panel (max-width: 36rem) {
  .log li {
    grid-template-columns: 10rem 1fr;
  }

  .log li > :is(.log-code, span:last-child) {
    grid-column: 1 / -1;
  }
}

.actions {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 0.5rem;
}

.actions > * {
  min-width: 0;
}

.fix {
  margin-inline-start: 0.5rem;
}
</style>
