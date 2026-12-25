<template>
  <FullPage tile="rehearsal" :status="t('rehearsal.summary')">
    <div class="banner ok page">
      <i class="pi pi-shield" aria-hidden="true"></i>
      <span>{{ t('rehearsal.banner') }}</span>
    </div>

    <div v-if="running" class="rh-running" role="status">
      <span class="dot" aria-hidden="true"></span>
      <span>{{ running.name ? t('app.labelled', { label: t('rehearsal.running'), value: running.name }) : t('rehearsal.running') }}</span>
      <Button id="rh-stop" class="push" :label="t('rehearsal.stop')" icon="pi pi-stop" severity="danger" @click="stop" />
    </div>

    <section class="section" aria-labelledby="rh-built-in">
      <div class="sec-head">
        <h2 id="rh-built-in" tabindex="-1">{{ t('rehearsal.builtIn') }}</h2>
        <span id="rh-speed" class="sr-only">{{ t('rehearsal.speed') }}</span>
        <div class="push">
          <SelectButton
            v-model="speed"
            :options="SPEEDS"
            :option-label="(s: Speed) => t(`rehearsal.speeds.${s}`)"
            :allow-empty="false"
            aria-labelledby="rh-speed"
          />
        </div>
      </div>

      <ul class="mode-grid">
        <li v-for="id in BUILT_IN" :key="id" class="mode-card">
          <div class="mode-top">
            <i :class="ICONS[id]" aria-hidden="true"></i>
            <b>{{ t(`rehearsal.scripts.${id}`) }}</b>
          </div>
          <p class="desc">{{ t(`rehearsal.descriptions.${id}`) }}</p>
          <div class="mode-act">
            <Button
              :label="t('rehearsal.start')"
              icon="pi pi-play"
              :disabled="!!running"
              @click="start(() => runBuiltIn(id, speed, t(`rehearsal.scripts.${id}`)))"
            />
          </div>
        </li>
      </ul>
    </section>

    <section class="own-card" aria-labelledby="rh-own">
      <h2 id="rh-own">{{ t('rehearsal.own') }}</h2>
      <div class="push">
        <FilePick
          input-id="rh-file"
          :label="t('rehearsal.file', { kb: SCRIPT_MAX_BYTES / 1024 })"
          :hint="t('rehearsal.fileHint', { kb: SCRIPT_MAX_BYTES / 1024 })"
          icon="pi pi-upload"
          accept=".json,application/json"
          :disabled="!!running"
          @pick="importFile"
        />
      </div>
    </section>

    <p v-if="failed" role="alert" class="error">{{ failed }}</p>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import SelectButton from 'openvue/selectbutton'
import { computed, nextTick, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError } from '../../../src/admin/api'
import FilePick from '../../../src/admin/FilePick.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { useLiveEvents } from '../../../src/admin/liveState'
import { BUILT_IN, SCRIPT_MAX_BYTES, type Speed, runBuiltIn, runScript, stopScript } from '../../../src/admin/rehearsal'

const SPEEDS: Speed[] = ['normal', 'double', 'burst']
const ICONS: Record<(typeof BUILT_IN)[number], string> = {
  checkins: 'pi pi-users',
  raid: 'pi pi-send',
  opening: 'pi pi-bolt',
  stop: 'pi pi-stop-circle',
}

const { t } = useI18n()
const speed = ref<Speed>('normal')
// The Host's own word, so the stop bar survives leaving the page, F5 and a second window. While a script runs, nothing
// else starts: 開始 and 匯入劇本 wait until it ends or is stopped.
const live = useLiveEvents()
const running = computed(() => live.value.rehearsal)
const failed = ref('')
// A run starting greys the buttons and one ending removes the stop bar: focus goes to the stop button or the list instead of the page.
watch(running, async (now) => {
  await nextTick()
  const at = document.activeElement
  if (at && at !== document.body && !at.matches(':disabled')) return
  document.getElementById(now ? 'rh-stop' : 'rh-built-in')?.focus()
})

function message(e: unknown) {
  if (!(e instanceof ApiError)) return String(e)
  const { line, step } = e.params as { line?: number | null; step?: number | null }
  if (line) return t('rehearsal.badLine', { line })
  if (step) return t('rehearsal.badStep', { step })
  return errorMessage(e.code)
}

async function start(run: () => ReturnType<typeof runScript>) {
  failed.value = ''
  try {
    await run()
  } catch (e) {
    failed.value = message(e)
  }
}

async function importFile(files: File[]) {
  const file = files[0]
  if (file) {
    const script = await file.text()
    // A script started meanwhile (another window, the drawer) keeps playing: the disabled button cannot stop a read
    // already under way.
    if (running.value) return
    await start(() => runScript(script, speed.value, file.name))
  }
}

async function stop() {
  try {
    await stopScript()
  } catch {
    // Already finished: nothing to stop.
  }
}
</script>

<style scoped>
.rh-running {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem;
  padding: 0.625rem 0.875rem;
  border-radius: 6px;
  margin-bottom: 1rem;
  background: var(--p-surface-900);
  box-shadow: inset 3px 0 0 var(--p-red-400);
  color: var(--p-text-color);
}

.dot {
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--p-red-400);
  flex-shrink: 0;
}

.section {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

.sec-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
}

.sec-head h2,
.own-card h2 {
  margin: 0;
}

.sec-head h2:focus {
  outline: none;
}

.push {
  margin-left: auto;
}

.mode-grid {
  list-style: none;
  margin: 0;
  padding: 0;
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(17rem, 100%), 1fr));
  gap: 1rem;
}


.mode-card {
  display: flex;
  flex-direction: column;
  gap: 0.625rem;
  padding: 1rem 1.125rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.mode-top {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  font-size: 1rem;
}

.mode-top i {
  color: var(--p-primary-400);
}

.desc {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  flex: 1;
}

.mode-act {
  display: flex;
  padding-top: 0.25rem;
}

/* The old prototype counts 600px itself as a phone: one card a row, its name and words on the left, 開始 at the right. */
@media (max-width: 600px) {
  .mode-grid {
    grid-template-columns: minmax(0, 1fr);
  }

  .mode-card {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.375rem 1rem;
    align-items: center;
  }

  .mode-act {
    grid-column: 2;
    grid-row: 1 / 3;
    padding-top: 0;
  }
}

.own-card {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem 1rem;
  margin-top: 1.25rem;
  padding: 1rem 1.25rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.error {
  margin-top: 0.75rem;
  color: var(--p-red-400);
}
</style>
