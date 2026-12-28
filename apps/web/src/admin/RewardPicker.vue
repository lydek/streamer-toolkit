<template>
  <!-- Next to the chat box: the channel's rewards, each with 播放效果 (only the local effect it is set to play:
       its sound and its video or GIF) and 模擬兌換 (that effect, plus the check-in stamp card when it is the check-in
       reward, all as `source=simulation`). No points are spent and nothing is recorded. -->
  <div ref="root" class="reward-picker" @keydown.esc="close">
    <Button
      ref="button"
      icon="pi pi-star"
      text
      rounded
      :aria-label="t('dock.rewards.open')"
      :aria-expanded="open"
      :aria-controls="panelId"
      @click="toggle"
    />
    <div v-if="open" :id="panelId" class="panel" role="group" :aria-label="t('dock.rewards.title')">
      <LoadFailed v-if="failed" :message="t('dock.rewards.loadFailed')" @retry="load" />
      <p v-else-if="!rewards">{{ t('app.loading') }}</p>
      <p v-else-if="!rewards.length">{{ t('dock.rewards.empty') }}</p>
      <template v-else>
        <div class="head">
          <b>{{ t('dock.rewards.title') }}</b>
          <InputText v-model="viewer" size="small" :maxlength="limits.twitch.loginMax" :placeholder="t('dock.rewards.viewerHint')" :aria-label="t('dock.rewards.viewer')" />
        </div>
        <ul class="list">
          <li v-for="r in rewards" :key="r.id">
            <span class="name"><b>{{ r.title }}</b><small>{{ r.cost }}</small></span>
            <Button
              :label="t('dock.rewards.play')"
              :aria-label="t('dock.rewards.playLabel', { title: r.title })"
              size="small"
              text
              :disabled="busy"
              @click="play(r)"
            />
            <Button
              :label="t('dock.rewards.simulate')"
              :aria-label="t('dock.rewards.simulateLabel', { title: r.title })"
              size="small"
              text
              :disabled="busy"
              @click="simulate(r)"
            />
          </li>
        </ul>
        <p class="note">{{ t('dock.rewards.note') }}</p>
      </template>
    </div>
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { onScopeDispose, ref, useId } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import { TOAST_MS, errorToast, infoToast, successToast } from './toasts'
import { simulateCheckin, testSound } from './simulate'
import LoadFailed from './LoadFailed.vue'
import limits from '../api/limits.json'

const { t } = useI18n()
const toast = useToast()
const panelId = useId()
const open = ref(false)
const busy = ref(false)
const failed = ref(false)
// Every reward of the channel, those made on Twitch too: playing or simulating one changes nothing there.
const rewards = ref<Schemas['ChannelReward'][]>()
const slots = ref<Schemas['SoundLibrary']['slots']>({})
const viewer = ref('')
// The check-in reward, while check-ins are on (a simulated redemption of it shows a stamp card).
const checkinReward = ref<string | null>(null)

// Read on every open: rewards, sound slots and the check-in reward change on other pages while the dock stays. Counted,
// so what an earlier open still waits for changes nothing in this one.
let opened = 0
async function toggle() {
  open.value = !open.value
  if (!open.value) return
  failed.value = false
  await load()
}
async function load() {
  const mine = ++opened
  try {
    const [list, library, modules, checkin] = await Promise.all([
      api(client.GET('/api/admin/rewards')),
      api(client.GET('/api/admin/sounds')),
      api(client.GET('/api/admin/modules')),
      api(client.GET('/api/admin/checkin/settings')).catch(() => null),
    ])
    if (mine !== opened) return
    rewards.value = list
    slots.value = library.slots
    const checkinOn = modules.some((m) => m.id === 'checkin' && m.enabled)
    checkinReward.value = checkinOn ? (checkin?.reward_id ?? null) : null
    failed.value = false
  } catch {
    if (mine === opened) failed.value = true
  }
}

// Esc, a click elsewhere and a reward's action close the panel.
const root = ref<HTMLElement>()
const button = ref<{ $el: HTMLElement }>()
function close() {
  if (!open.value) return
  open.value = false
  button.value?.$el.focus()
}
const outside = (e: Event) => {
  // Not `contains`: the control pressed may be gone by now (a retry that took its own button away).
  if (!root.value || !e.composedPath().includes(root.value)) open.value = false
}
document.addEventListener('click', outside)
onScopeDispose(() => document.removeEventListener('click', outside))

/** Plays the reward's sound (when it has one) and its video or GIF (when it has a rule); whether anything played. */
async function effect(r: Schemas['Reward']) {
  // A reward with several sounds plays one of them, as a redemption would.
  const chosen = slots.value[`reward.${r.id}`]
  const sound = Array.isArray(chosen) ? chosen[Math.floor(Math.random() * chosen.length)] : chosen
  let played = false
  if (sound && sound !== 'silent') {
    await testSound(sound)
    played = true
  }
  try {
    await api(client.POST('/api/admin/screen-tools/media-rules/{reward_id}/test', { params: { path: { reward_id: r.id } } }))
    played = true
  } catch (e) {
    if (!(e instanceof ApiError && e.code === 'media.not_found')) throw e
  }
  return played
}

async function act(r: Schemas['Reward'], run: () => Promise<string | null>) {
  busy.value = true
  const mine = opened
  try {
    const done = await run()
    toast.add(done ? successToast(done) : { ...infoToast(t('dock.rewards.none', { title: r.title })), life: TOAST_MS.short })
    if (mine === opened) close()
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
  } finally {
    busy.value = false
  }
}

const play = (r: Schemas['Reward']) => act(r, async () => ((await effect(r)) ? t('dock.rewards.played', { title: r.title }) : null))

/** The supported simulated parts of a redemption: its effect, and the stamp card for the check-in reward. */
const simulate = (r: Schemas['Reward']) =>
  act(r, async () => {
    let done = await effect(r)
    if (r.id === checkinReward.value) {
      await simulateCheckin({ stamps: 1, userName: viewer.value.trim() || undefined })
      done = true
    }
    return done ? t('dock.rewards.simulated', { title: r.title }) : null
  })
</script>

<style scoped>
/* The panel spans the chat box's row: the row (`.composer`, ChatComposer.vue) is the positioned parent. */
.panel {
  position: absolute;
  left: 0.5rem;
  right: 0.5rem;
  bottom: calc(100% + 0.375rem);
  z-index: 9;
  display: grid;
  gap: 0.5rem;
  padding: 0.75rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 6px;
  background: var(--p-surface-900);
  box-shadow: 0 0.5rem 1.5rem rgb(0 0 0 / calc(0.5 * var(--tk-shadow-scale, 1)));
}

.panel p {
  margin: 0;
}

.head {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.head b {
  flex: none;
  font-size: 0.875rem;
}

.head :deep(.p-inputtext) {
  flex: 1;
  min-width: 0;
  padding: 0.3125rem 0.5rem;
  font-size: 0.8125rem;
}

.list {
  display: grid;
  gap: 0.125rem;
  max-height: 16rem;
  margin: 0;
  padding: 0;
  overflow-y: auto;
  list-style: none;
}

.list li {
  display: flex;
  align-items: center;
  gap: 0.25rem;
  padding: 0.25rem 0.375rem;
  border-radius: 4px;
  font-size: 0.875rem;
}

.list li:hover {
  background: var(--p-surface-800);
}

/* A long name wraps; its cost and the two buttons keep their width. */
.name {
  display: flex;
  flex: 1 1 auto;
  align-items: baseline;
  gap: 0.375rem;
  min-width: 0;
  margin-right: auto;
}

.name b {
  min-width: 0;
  overflow-wrap: anywhere;
}

.name small {
  flex: none;
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
  white-space: nowrap;
}

.list :deep(.p-button) {
  flex: none;
  padding: 0.125rem 0.5rem;
  font-size: 0.8125rem;
  white-space: nowrap;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}
</style>
