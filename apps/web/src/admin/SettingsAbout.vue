<template>
  <section v-show="shown" aria-labelledby="about">
    <h2 id="about" tabindex="-1">{{ t('settings.about') }}</h2>
    <FormPanel :heading="t('settings.about')">
      <FormRow :label="t('settings.version')">
        <span class="copyable">{{ t('app.name') }} {{ version }}</span>
        <!-- Looks now, whatever the automatic check is set to; a dev build has nowhere to look. -->
        <span class="check-now">
          <Button
            :label="t('settings.checkNow.button')"
            text
            size="small"
            :disabled="!canCheck || checking"
            :aria-describedby="canCheck ? undefined : 'check-now-why'"
            @click="checkNow"
          />
          <span v-if="!canCheck" id="check-now-why" class="muted">{{ t('settings.checkNow.unavailable') }}</span>
          <span v-else-if="checking" role="status">{{ t('settings.checkNow.checking') }}</span>
          <span v-else-if="checkResult && checkResult.result !== 'up_to_date'" :role="checkResult.result === 'failed' ? 'alert' : 'status'">{{ checkText(checkResult) }}</span>
          <!-- The header notice stays away while the check is off or this version was skipped: download from here. -->
          <Button
            v-if="!checking && checkResult?.result === 'available'"
            :label="t('update.download')"
            icon="pi pi-external-link"
            size="small"
            text
            @click="download"
          />
        </span>
      </FormRow>
      <FormRow :label="t('settings.licenseLabel')">{{ t('settings.license') }}</FormRow>
      <details class="more" @toggle="(e) => (e.target as HTMLDetailsElement).open && loadLicenses()">
        <summary><i class="pi pi-chevron-right" aria-hidden="true"></i>{{ t('settings.thirdParty') }}</summary>
        <LoadFailed v-if="licensesFailed" :message="t('home.loadFailed')" @retry="loadLicenses" />
        <p v-else-if="licenses === undefined">{{ t('app.loading') }}</p>
        <!-- Plain text: interpolation escapes it. Focusable so the keyboard can scroll it. -->
        <pre v-else class="licenses" tabindex="0" :aria-label="t('settings.thirdParty')">{{ licenses }}</pre>
      </details>
    </FormPanel>
  </section>
</template>

<script setup lang="ts">
import { invoke } from '@tauri-apps/api/core'
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { version } from '../../../desktop/tauri.conf.json'
import { errorMessage } from '../i18n'
import { type Schemas, api, client } from './api'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import LoadFailed from './LoadFailed.vue'
import { errorToast, infoToast } from './toasts'

// Settings › about. `canCheck`: whether this build has anywhere to look for a new version (the update check's read).
defineProps<{ shown: boolean; canCheck: boolean }>()
const { t } = useI18n()
const toast = useToast()

// 「檢查新版」 in About: its own answer, apart from the automatic check and the skipped release.
const checking = ref(false)
const checkResult = ref<Schemas['ManualCheck']>()
// Nothing newer is said in a toast; the rest stays beside the button.
const checkText = (c: Schemas['ManualCheck']) =>
  c.result === 'available'
    ? t(c.skipped ? 'settings.checkNow.availableSkipped' : 'settings.checkNow.available', { version: c.version })
    : t(`settings.checkNow.${c.result}`)
async function checkNow() {
  checking.value = true
  checkResult.value = undefined
  try {
    checkResult.value = await api(client.POST('/api/admin/update/check-now'))
    if (checkResult.value.result === 'up_to_date') toast.add(infoToast(t('settings.upToDate')))
  } catch {
    checkResult.value = { result: 'failed', version: null, skipped: false }
  } finally {
    checking.value = false
  }
}

// The command opens a fixed releases page; it takes no URL.
async function download() {
  try {
    await invoke('open_download_page')
  } catch (e) {
    toast.add(errorToast(errorMessage(String(e))))
  }
}

// Generated at release build time (scripts/third-party-licenses.mjs) into the frontend's public folder, so dev
// builds have none and show the load failure.
const licenses = ref<string>()
const licensesFailed = ref(false)
async function loadLicenses() {
  if (licenses.value !== undefined) return
  try {
    const res = await fetch('/THIRD_PARTY_LICENSES.txt')
    if (!res.ok || !res.headers.get('content-type')?.startsWith('text/plain')) throw new Error(String(res.status))
    licenses.value = await res.text()
    licensesFailed.value = false
  } catch {
    licensesFailed.value = true
  }
}
</script>

<style scoped>
.check-now {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  margin-inline-start: 0.75rem;
}

/* The about panel's third-party licenses, under its rows. */
.more {
  padding: 0.625rem 0;
  border-top: 1px solid var(--p-surface-800);
}

.more summary {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  list-style: none;
  cursor: pointer;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.more summary::-webkit-details-marker {
  display: none;
}

.more summary .pi {
  font-size: 0.75rem;
  transition: transform 0.15s;
}

.more[open] summary .pi {
  transform: rotate(90deg);
}

.more summary:hover {
  color: var(--p-text-color);
}

.licenses {
  font-size: 0.75rem;
  max-height: 60vh;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
}
</style>
