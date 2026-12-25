<template>
  <!-- One stage block on home: 開播前檢查 (`checklist`), or the session (`session`: 本場直播 while live, 本場摘要
       after). The stage itself and its data are shared through `stage` (stage.ts). -->
  <section v-if="part === 'checklist'" class="stage" :aria-labelledby="headingId">
    <div class="head">
      <h2 :id="headingId">{{ t('home.blocks.checklist') }}</h2>
      <span class="ready">{{ t('stage.checks.ready', { ok: checks.filter((c) => c.ok).length, all: checks.length }) }}</span>
      <!-- Folded, only this row shows, whatever is still not ready: the count says how many are. -->
      <Button
        ref="foldButton"
        :label="t(openChecks ? 'stage.checks.fold' : 'stage.checks.unfold')"
        :icon="openChecks ? 'pi pi-angle-up' : 'pi pi-angle-down'"
        text
        size="small"
        :aria-expanded="openChecks"
        :aria-controls="`${headingId}-list`"
        @click="openChecks = !openChecks"
      />
    </div>
    <ul :id="`${headingId}-list`" class="plain checks" v-show="openChecks">
      <li v-for="c in listed" :key="c.id" :class="c.ok ? 'ok' : c.warn ? 'warn' : 'bad'">
        <i :class="c.ok ? 'pi pi-check-circle' : c.warn ? 'pi pi-exclamation-circle' : 'pi pi-times-circle'" aria-hidden="true"></i>
        <span>{{ textOf(c) }}</span>
        <!-- An overlay is fixed on the OBS sources page, which adds it to a scene. -->
        <ObsStatusLink v-if="!c.ok && c.id.startsWith('overlay.')" :overlay="pathOf(c)" class="fix" />
        <Button v-else-if="!c.ok && c.action" :label="c.action.label" :aria-label="t('app.labelled', { label: c.action.label, value: textOf(c) })" text size="small" class="fix short" @click="act(c.action)" />
        <RouterLink v-else-if="!c.ok" :to="c.fix" class="fix short">{{ c.fixLabel ?? t('stage.checks.fix') }}</RouterLink>
      </li>
      <!-- With OBS connected on this PC, the overlays not in it yet make one line that adds them all to the scene on
           air, at their suggested size; where they go in it is left to OBS. -->
      <li v-if="missing.length" class="warn">
        <i class="pi pi-exclamation-circle" aria-hidden="true"></i>
        <span>{{ t('stage.checks.missing', { n: missing.length, names: missingNames }) }}</span>
        <Button :label="t('stage.checks.addAll')" text size="small" class="fix" @click="addAll" />
      </li>
    </ul>
  </section>
  <section v-else class="stage" :aria-labelledby="headingId">
    <div class="head">
      <h2 :id="headingId">{{ t(shown === 'live' ? 'home.blocks.stats' : 'home.blocks.summary') }}</h2>
      <slot name="actions" />
    </div>
    <p v-if="failed" role="alert">{{ failed }}</p>
    <p v-else-if="notLive" class="muted">{{ t('stage.notLive') }}</p>
    <p v-else-if="!session" class="muted">{{ shown === 'live' ? t('stage.waiting') : t('stage.noStream') }}</p>
    <template v-else>
      <!-- The peak viewer count is a number too: masked like the others. -->
      <p v-if="session.peakViewers != null && maskable" class="line">
        {{ when }} ·
        <button type="button" class="value toggle inline" :class="{ masked: masked?.('stats.peak') }" :aria-label="toggleLabel('peak', session.peakViewers)" @click="emit('toggleNumber', 'stats.peak')">
          {{ t('stage.peak', { n: masked?.('stats.peak') ? MASKED : session.peakViewers }) }}
        </button>
      </p>
      <p v-else class="line">{{ line }}</p>
      <ul class="plain stats">
        <li v-for="s in stats" :key="s.key">
          <!-- While numbers are masked (下播後) each is a button that shows just that one, and masks it again. -->
          <button
            v-if="maskable"
            type="button"
            class="value toggle"
            :class="{ masked: masked?.(numberId(s.key)) }"
            :aria-label="toggleLabel(s.key, s.value)"
            @click="emit('toggleNumber', numberId(s.key))"
          >
            {{ masked?.(numberId(s.key)) ? MASKED : formatNumber(s.value) }}
          </button>
          <span v-else class="value">{{ formatNumber(s.value) }}</span>
          <span class="label">{{ t(`stage.stats.${s.key}`) }}</span>
        </li>
      </ul>
      <div v-if="session.endedAt" class="export">
        <Button :label="t('record.export')" icon="pi pi-download" severity="secondary" :disabled="exporting" @click="exportIt" />
        <!-- After the stream, a way to 設定 › 資料與備份 (its heading takes focus). -->
        <RouterLink to="/settings/backup#backup" class="p-button p-button-secondary backup-link">
          <i class="pi pi-database" aria-hidden="true"></i>{{ t('record.backup') }}
        </RouterLink>
        <p v-if="exportNotice" :role="exportNotice.error ? 'alert' : 'status'">{{ exportNotice.text }}</p>
      </div>
    </template>
  </section>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, ref, useId, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError, api, client } from '../../../src/admin/api'
import { OVERLAYS, addOverlay, missingFrom, useObsSources } from '../../../src/admin/obsSources'
import { useExtraChecks } from '../../../src/admin/extraChecks'
import { keepFocus } from '../../../src/admin/page'
import type { Check } from '../../../src/admin/preStream'
import type { StageState } from './stage'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import { errorToast, infoToast, successToast, warnToast } from '../../../src/admin/toasts'
import { formatList, formatNumber } from '../../../src/format'
import { MASKED } from '../../../src/admin/units'

/** `maskable`: the session's numbers can be masked one by one (`toggleNumber` with the number's ID); `masked`: which show
 * as 「––」 now. */
const props = defineProps<{ part: 'checklist' | 'session'; stage: StageState; maskable?: boolean; masked?: (id: string) => boolean }>()
const emit = defineEmits<{ toggleNumber: [id: string] }>()
const { t } = useI18n()
// The Host keeps revealed IDs in lowercase, digits, `.` and `-`: `chatMessages` is `stats.chat-messages`.
const numberId = (key: string) => `stats.${key.replace(/[A-Z]/g, (c) => `-${c.toLowerCase()}`)}`
const toggleLabel = (key: string, value: number) =>
  props.masked?.(numberId(key))
    ? t('app.labelled', { label: t('home.numbers.reveal'), value: t(`stage.stats.${key}`) })
    : t('app.labelled', { label: t('home.numbers.mask'), value: `${t(`stage.stats.${key}`)} ${formatNumber(value)}` })
// A stage may hold both 本場直播 and 本場摘要 (both `session`), so each block names its own heading.
const headingId = useId()
// The state object never changes for a block, so its refs are unpacked once for the template.
const { shown, failed, notLive, session, when, line, stats, exporting, exportNotice, exportIt } =
  props.stage
const extra = props.part === 'checklist' ? useExtraChecks() : undefined
// The connections, then what this stream uses, then the overlays.
const checks = computed(() => {
  const all = props.stage.checks.value
  const overlays = all.filter((c) => c.id.startsWith('overlay.'))
  return [...all.filter((c) => !overlays.includes(c)), ...(extra?.value ?? []), ...overlays]
})
const textOf = (c: Check) => c.text ?? t(`stage.checks.${c.id}.${c.ok ? 'ok' : 'bad'}`)
// 開播前檢查 starts unfolded.
const openChecks = ref(true)
const foldButton = ref<{ $el: HTMLElement }>()
// A check that is fixed goes, and its button with it.
async function act(action: NonNullable<Check['action']>) {
  await action.run()
  await keepFocus(() => foldButton.value?.$el)
}

const toast = useToast()
const pathOf = (c: Check) => `/overlay/${c.id.slice('overlay.'.length)}/`
const obsUp = computed(() => checks.value.some((c) => c.id === 'obs' && c.ok))
// Where the overlays are in OBS (for 開播前檢查 only), read again once OBS connects.
const obs = props.part === 'checklist' ? useObsSources() : undefined
watch(obsUp, (up) => {
  if (up && obs) useObsSources(true)
})
// OBS connected on this PC with a scene on air: the overlays not in OBS yet, merged into one line. Otherwise each keeps
// its own line and link to the OBS sources page.
const missing = computed(() => {
  const d = obs?.value
  if (!obsUp.value || !d?.connected || !d.local || !d.live_scene) return []
  return checks.value.filter((c) => !c.ok && c.id.startsWith('overlay.'))
})
const listed = computed(() => checks.value.filter((c) => !missing.value.includes(c)))
const missingNames = computed(() =>
  formatList(missing.value.map((c) => t(`obsSources.names.${OVERLAYS.find((o) => o.path === pathOf(c))?.id}`))),
)

/** Adds the missing overlays to the scene on air, one by one, leaving out any already in it (a group or a nested scene
 *  counts), as OBS has it right now. One toast says how it went. */
let adding = false
async function addAll() {
  if (adding) return
  adding = true
  try {
    const data = await api(client.GET('/api/admin/obs/sources'))
    const scene = data.live_scene
    if (!data.connected || !data.local || !scene) return toast.add(errorToast(t('stage.checks.addFailed')))
    const rows = missingFrom(scene, missing.value.map(pathOf), data)
    if (!rows.length) return toast.add(infoToast(t('stage.checks.alreadyIn', { scene })))
    let added = 0
    let failed = 0
    for (const r of rows) {
      await addOverlay(scene, r, t).then(
        () => added++,
        () => failed++,
      )
    }
    if (!failed) toast.add(successToast(t('stage.checks.added', { n: added, scene })))
    else if (added) toast.add(warnToast(t('stage.checks.addedSome', { added, failed, scene })))
    else toast.add(errorToast(t('stage.checks.addFailed')))
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
  } finally {
    adding = false
    useObsSources(true)
  }
}
</script>

<style scoped>
.stage {
  display: grid;
  gap: 0.5rem;
  padding: 1rem 1.125rem;
  border: 1px solid var(--p-surface-500);
  border-radius: 6px;
  background: var(--p-surface-900);
}

.stage h2 {
  margin: 0;
}

.muted,
.label {
  color: var(--p-text-muted-color);
}

.line {
  margin: 0;
  font-variant-numeric: tabular-nums;
}

.head {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.25rem 1rem;
}

.ready {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* One row per check with a line between rows, as in the prototype. */
.plain {
  list-style: none;
  padding: 0;
}

.checks {
  display: grid;
  margin: 0;
}

/* The OBS tag or the button that adds all drops to its own line before it squeezes the item's name. A short link or
   button stays on the item's line, and the text wraps beside it. */
.checks li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.625rem;
  min-height: 2.75rem;
  padding: 0.375rem 0;
}

.checks li:has(> .short) {
  flex-wrap: nowrap;
}

.checks li > span {
  flex: 1 1 10rem;
  min-width: 0;
  overflow-wrap: anywhere;
}

.checks li + li {
  border-top: 1px solid var(--p-surface-700);
}

.checks .ok > .pi {
  color: var(--p-green-400);
}

.checks .warn > .pi {
  color: var(--p-yellow-400);
}

.checks .bad > .pi {
  color: var(--p-red-400);
}

.fix {
  flex-shrink: 0;
  margin-left: auto;
  white-space: nowrap;
}

.export {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
}

.export p {
  margin: 0;
}

.stats {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem 1.5rem;
}

.stats li {
  display: grid;
}

.value {
  font-size: 1.25rem;
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

button.value.toggle.inline {
  font-size: inherit;
}

button.value.toggle {
  padding: 0;
  border: 0;
  background: none;
  color: inherit;
  font-family: inherit;
  text-align: start;
  cursor: pointer;
}

button.value.masked,
button.value.toggle:not(.masked):hover {
  color: var(--p-text-muted-color);
}

button.value.masked:hover {
  color: var(--p-text-color);
}

.label {
  font-size: 0.8125rem;
}
</style>
