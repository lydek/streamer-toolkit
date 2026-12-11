<template>
  <!-- 登入 step: the permissions are ticked on the page itself, then the device code. Coming back starts from the list. -->
  <template v-if="!expires">
    <p class="plain">{{ t('setup.signIn.pick') }}</p>
    <ul class="pick">
      <li>
        <Checkbox :model-value="true" binary disabled input-id="ob-base" />
        <label for="ob-base">
          <span>{{ t('features.scopes.base') }}</span>
          <code>{{ BASE_SCOPES.join('、') }}</code>
        </label>
      </li>
      <li v-for="f in rows" :key="f.id">
        <Checkbox v-model="ticked" :value="f.id" :input-id="`ob-${f.id}`" />
        <label :for="`ob-${f.id}`">
          <span>{{ t(`features.${f.id}.name`) }}</span>
          <small>{{ t(`features.${f.id}.desc`) }}</small>
          <code>{{ f.scopes.join('、') }}</code>
        </label>
      </li>
    </ul>
    <div><Button :label="t('setup.signIn.getCode')" icon="pi pi-sign-in" @click="getCode" /></div>
  </template>
  <template v-else>
    <p class="plain">{{ t('setup.signIn.how') }}</p>
    <p class="code" aria-live="polite">{{ CODE }}</p>
    <div class="actions">
      <!-- The desktop app opens Twitch here; the prototype has nowhere to go. -->
      <Button :label="t('twitch.openActivate')" icon="pi pi-external-link" />
      <Button :label="t('twitch.copyCode')" icon="pi pi-copy" severity="secondary" @click="copyCode" />
    </div>
    <p v-if="left > 0" class="waiting">
      <i class="pi pi-spin pi-spinner" aria-hidden="true"></i>{{ t('setup.signIn.waiting') }}
      <span class="muted">{{ t('twitch.expiresIn', { time: `${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}` }) }}</span>
    </p>
    <p v-else class="gone">
      <i class="pi pi-clock" aria-hidden="true"></i>{{ t('setup.signIn.expired') }}
      <Button :label="t('setup.signIn.again')" text @click="start" />
    </p>
  </template>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import { useToast } from 'openvue/usetoast'
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { api, client } from '../../../src/admin/api'
import { SCOPE_ROWS, isOn, pickedElsewhere, reloadModules, useModules } from '../../../src/admin/features'
import { twitchOverview } from '../../../src/admin/status'
import { showUnbuilt } from '../../../src/admin/tabs'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { BASE_SCOPES } from '../settings/baseScopes'

// The old prototype's demo code; a device code lasts 30 minutes.
const CODE = 'WDJB-MJHT'
const LASTS = 30 * 60 * 1000

const { t } = useI18n()
const toast = useToast()
const { modules } = useModules()
const rows = SCOPE_ROWS.filter((f) => f.module || f.optional || showUnbuilt())

const ticked = ref<string[]>([])
const granted = computed(() => new Set(twitchOverview.value?.scopes ?? []))
watch(
  [granted, modules],
  () => {
    ticked.value = rows
      .filter((f) => !pickedElsewhere(f) && (f.scopes.every((s) => granted.value.has(s)) || isOn(f, modules.value ?? [])))
      .map((f) => f.id)
  },
  { immediate: true },
)

const expires = ref(0)
const now = ref(Date.now())
const left = computed(() => Math.max(0, Math.ceil((expires.value - now.value) / 1000)))
const clock = window.setInterval(() => (now.value = Date.now()), 1000)
onBeforeUnmount(() => window.clearInterval(clock))
function start() {
  now.value = Date.now()
  expires.value = now.value + LASTS
}

async function getCode() {
  start()
  // A ticked feature that is off turns on.
  for (const f of rows.filter((f) => ticked.value.includes(f.id) && f.module && !isOn(f, modules.value ?? [])))
    await api(client.PUT('/api/admin/modules/{id}', { params: { path: { id: f.module! } }, body: { enabled: true, close: false } }))
  await reloadModules()
}

async function copyCode() {
  try {
    await navigator.clipboard.writeText(CODE)
    toast.add(successToast(t('twitch.codeCopied')))
  } catch {
    toast.add(errorToast(t('chat.copyFailed')))
  }
}
</script>

<style scoped>
.plain,
.code,
.waiting,
.gone {
  margin: 0;
}

.pick {
  display: grid;
  gap: 0.125rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.pick li {
  display: flex;
  align-items: flex-start;
  gap: 0.75rem;
  padding: 0.5rem 0.625rem;
}

.pick label {
  display: grid;
  min-width: 0;
}

.pick small,
.pick code,
.muted {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.pick code {
  overflow-wrap: anywhere;
}

.code {
  font-size: 1.5rem;
  font-weight: 600;
  letter-spacing: 0.1em;
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.waiting,
.gone {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
}
</style>
