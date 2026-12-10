<template>
  <!-- Three cards, as the other settings sections: connections first, then performance, then the log. -->
  <div class="stack cards">
    <section class="stack card" aria-labelledby="ts-connections">
      <div class="head">
        <h3 id="ts-connections">{{ t('troubleshoot.connections') }}</h3>
        <Button :label="t('troubleshoot.check')" icon="pi pi-refresh" text :disabled="checking" @click="check" />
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
          <RouterLink v-if="!conn.eventsub_connected" to="/settings/connections#twitch" class="fix">{{ t('troubleshoot.fix') }}</RouterLink>
        </dd>
        <dt>OBS</dt>
        <dd>
          <span class="dot" :class="obsUp ? 'ok' : 'bad'" aria-hidden="true"></span>
          {{ t(obsUp ? 'troubleshoot.connected' : 'troubleshoot.disconnected') }}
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
      <ol v-else class="plain log">
        <li v-for="(l, i) in lines" :key="i" :data-level="l.level">
          <time :datetime="l.at">{{ formatTime(l.at) }}</time>
          <span class="level">{{ l.level }}</span>
          <code v-if="l.code">{{ l.code }}</code>
          <span>{{ l.message }}</span>
        </li>
      </ol>
      <div class="actions">
        <Button :label="t('troubleshoot.openFolder')" icon="pi pi-folder-open" severity="secondary" @click="openFolder" />
        <Button :label="t('troubleshoot.export')" icon="pi pi-download" severity="secondary" @click="exportReport" />
      </div>
      <p v-if="notice" class="copyable" :role="notice.error ? 'alert' : 'status'">{{ notice.text }}</p>
    </section>
  </div>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import Select from 'openvue/select'
import { computed, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { type Schemas, api, client } from './api'
import PerformancePanel from './PerformancePanel.vue'
import { saveFile } from './save'
import { obsConnected } from './status'

type Level = 'error' | 'warn' | 'info'
const LEVELS: Level[] = ['error', 'warn', 'info']

const { t, locale } = useI18n()
const conn = shallowRef<Schemas['Connections']>()
// OBS follows the live state like every other OBS status; the read only covers the time it is unknown.
const obsUp = computed(() => obsConnected.value ?? conn.value?.obs_connected)
const twitch = shallowRef<Schemas['Overview']>()
const checking = ref(false)
const level = ref<Level>('warn')
const lines = shallowRef<Schemas['LogLine'][]>()
const notice = ref<{ text: string; error: boolean }>()
const formatTime = (iso: string) => new Date(iso).toLocaleString(locale.value, { dateStyle: 'short', timeStyle: 'medium' })

async function check() {
  checking.value = true
  try {
    // The first-chat source is part of the Twitch overview, not of the connection checks.
    ;[conn.value, twitch.value] = await Promise.all([
      api(client.GET('/api/admin/diagnostics/connections')),
      api(client.GET('/api/admin/twitch')).catch(() => undefined),
    ])
  } catch {
    // The checks stay as they were; the next one tries again.
  } finally {
    checking.value = false
  }
}

async function loadLog() {
  try {
    lines.value = await api(client.GET('/api/admin/diagnostics/logs', { params: { query: { level: level.value } } }))
  } catch {
    lines.value = []
  }
}

async function openFolder() {
  notice.value = undefined
  try {
    await invoke('open_logs_folder')
  } catch (e) {
    notice.value = { text: errorMessage(String(e)), error: true }
  }
}

async function exportReport() {
  notice.value = undefined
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
    if (saved) notice.value = { text: t('troubleshoot.exported'), error: false }
  } catch (e) {
    notice.value = { text: String(e), error: true }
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

.facts {
  display: grid;
  grid-template-columns: max-content 1fr;
  gap: 0.25rem 1rem;
  margin: 0;
}

.facts dd {
  margin: 0;
}

/* A narrow settings column: each name above its value. */
@container panel (max-width: 36rem) {
  .facts {
    grid-template-columns: minmax(0, 1fr);
  }

  .facts dd {
    margin-bottom: 0.5rem;
  }
}

.log {
  max-height: 20rem;
  overflow-y: auto;
  font-size: 0.875rem;
}

.log li {
  display: flex;
  flex-wrap: wrap;
  gap: 0.25rem 0.75rem;
  padding: 0.25rem 0;
  border-bottom: 1px solid var(--p-content-border-color);
}

.log li[data-level='ERROR'] .level {
  color: var(--p-red-400);
}

.log li[data-level='WARN'] .level {
  color: var(--p-yellow-400);
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.fix {
  margin-inline-start: 0.5rem;
}
</style>
