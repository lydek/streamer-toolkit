<template>
  <!-- Changes made by hand, newest first; `named` for everyone's, where each line says who. -->
  <p v-if="!entries.length" class="muted none">{{ t('viewers.noHistory') }}</p>
  <ol v-else class="copyable">
    <li v-for="(e, i) in entries" :key="i">
      <time :datetime="e.at">{{ when(e.at) }}</time>
      <span><b v-if="named">{{ e.user_name }}</b> {{ text(e) }}</span>
      <span v-if="e.reason" class="note">{{ e.reason }}</span>
    </li>
  </ol>
</template>

<script setup lang="ts">
import { useI18n } from 'vue-i18n'
import type { Schemas } from './api'
import { clockText, dayText } from './chatLogView'

type Entry = Schemas['ViewerHistoryEntry']
defineProps<{ entries: Entry[]; named?: boolean }>()
const { t } = useI18n()

const when = (at: string) => `${dayText(at)} ${clockText(at)}`

function text(e: Entry) {
  if (e.kind === 'deduction') return t('viewers.deducted', { n: e.amount ?? 0 })
  if (e.kind === 'marked_test') return t('viewers.markedTest')
  if (e.kind === 'unmarked_test') return t('viewers.unmarkedTest')
  if (e.kind === 'joined') return t('viewers.joined', { name: e.group ?? '' })
  if (e.kind === 'left') return t('viewers.left', { name: e.group ?? '' })
  // A check-in for the day it was recorded on was 登記今天, not a back-fill.
  const day = e.business_day ?? ''
  if (day === new Date(e.at).toLocaleDateString('sv')) return t('viewers.registered')
  return t('viewers.backfilled', { day: day.slice(5).replace('-', '/') })
}
</script>

<style scoped>
.none {
  margin: 0.375rem 0 0;
}

ol {
  display: grid;
  gap: 0.375rem;
  margin: 0.375rem 0 0;
  padding: 0;
  font-size: 0.875rem;
  list-style: none;
}

li {
  display: grid;
  grid-template-columns: 6.5rem 1fr;
  gap: 0 0.75rem;
}

.note {
  grid-column: 2;
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
  overflow-wrap: anywhere;
}

.muted {
  color: var(--p-text-muted-color);
}
</style>
