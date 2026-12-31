<template>
  <section class="stack" aria-labelledby="ts-perf">
    <p v-if="perf?.warning" role="alert" class="warning">
      {{ t('performance.warning', { n: perf.obs?.dropped_percent?.toFixed(1) }) }}
    </p>
    <h3 id="ts-perf">{{ t('performance.heading') }}</h3>
    <p v-if="!perf">{{ t('app.loading') }}</p>
    <dl v-else class="metrics">
      <div v-for="m in metrics" :key="m.label">
        <dt>{{ m.label }}</dt>
        <dd>
          {{ m.value }} <small v-if="m.note">{{ m.note }}</small>
          <!-- The number above says it; the bar is the same figure drawn. -->
          <span class="bar" aria-hidden="true"><i :class="{ good: m.good }" :style="{ width: `${Math.min(100, m.bar)}%` }"></i></span>
        </dd>
      </div>
    </dl>
  </section>
</template>

<script setup lang="ts">
import { computed, onBeforeUnmount, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatNumber } from '../format'
import { type Schemas, api, client } from './api'
import { EMPTY } from './units'

const { t } = useI18n()
const perf = shallowRef<Schemas['Performance'] | null>()
const percent = (n: number) => `${+n.toFixed(1)}%`
const gb = (mb: number) => +(mb / 1024).toFixed(1)

const metrics = computed(() => {
  const p = perf.value
  if (!p) return []
  const obs = p.obs
  return [
    { label: t('performance.cpu'), value: percent(p.cpu_percent), bar: p.cpu_percent },
    { label: t('performance.memory'), value: t('performance.memoryOf', { used: gb(p.memory_used_mb), total: gb(p.memory_total_mb) }), bar: (p.memory_used_mb / p.memory_total_mb) * 100 },
    { label: t('performance.obsCpu'), value: obs ? percent(obs.cpu_percent) : EMPTY, bar: obs?.cpu_percent ?? 0 },
    {
      label: t('performance.dropped'),
      note: t('performance.droppedWindow'),
      value: obs?.dropped_percent != null ? percent(obs.dropped_percent) : EMPTY,
      // Drawn ten times as wide, so the share worth worrying about shows.
      bar: (obs?.dropped_percent ?? 0) * 10,
      good: !p.warning,
    },
    {
      label: t('performance.bitrate'),
      value: obs?.bitrate_kbps != null ? t('performance.kbps', { n: formatNumber(obs.bitrate_kbps) }) : EMPTY,
      bar: (obs?.bitrate_kbps ?? 0) / 66.7,
      good: true,
    },
    { label: t('performance.app'), value: `${t('performance.mb', { n: p.app_memory_mb })} · ${percent(p.app_cpu_percent)} CPU`, bar: p.app_cpu_percent },
  ]
})

// A read still waiting when the next tick comes is not doubled; the tick is skipped.
let loading = false
let gone = false
let first: ReturnType<typeof setTimeout> | undefined
async function load() {
  // A hidden window shows no numbers; the next tick after it is back reads them.
  if (gone || loading || document.hidden) return
  loading = true
  try {
    const next = await api(client.GET('/api/admin/performance'))
    if (next) perf.value = next
    // The Host reads this computer's numbers only while the page is open; the first, also after the window was hidden, are
    // there in a moment.
    clearTimeout(first)
    if (!next && !gone) first = setTimeout(() => void load(), 500)
  } catch {
    // The last numbers stay until the next sample.
  } finally {
    loading = false
  }
}

// The Host samples every 2 s.
const timer = setInterval(() => void load(), 2000)
onBeforeUnmount(() => {
  gone = true
  clearInterval(timer)
  clearTimeout(first)
})
void load()
</script>

<style scoped>
.warning {
  padding: 0.5rem 0.75rem;
  border-radius: 6px;
  background: var(--p-surface-800);
}

h3 {
  margin: 0;
}

.bar {
  display: block;
  height: 0.25rem;
  margin-top: 0.25rem;
  border-radius: 2px;
  background: var(--p-surface-800);
  overflow: hidden;
}

.bar i {
  display: block;
  height: 100%;
  background: var(--p-primary-color);
}

.bar i.good {
  background: var(--p-green-500);
}

/* Each figure with its name. */
.metrics {
  display: grid;
  /* `.stack` would shrink the grid to its content. */
  align-self: stretch;
  grid-template-columns: repeat(auto-fill, minmax(min(8rem, 100%), 1fr));
  gap: 0.75rem 1rem;
  margin: 0;
}

.metrics dt {
  color: var(--p-surface-300);
}

.metrics dd {
  margin: 0;
  font-weight: 700;
}

.metrics small {
  color: var(--p-text-muted-color);
  font-weight: 400;
  margin-inline-start: 0.25rem;
  font-size: 0.75rem;
}
</style>
