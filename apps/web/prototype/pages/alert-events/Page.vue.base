<template>
  <!-- 每種事件: each alert kind's sound, with a test that plays the kind with the current template and sound. -->
  <FullPage tile="alerts" overlay="alerts">
    <LoadFailed v-if="secondsFailed" :message="secondsFailed" @retry="loadSeconds" />
    <SoundSlots
      built-in
      volumes
      layout="table"
      :extra-label="t('alerts.seconds.title')"
      :slots="KINDS.map((k) => ({ slot: `alert.${k}`, label: t(`alerts.kinds.${k}`), unbuilt: isUnbuiltKind(k) }))"
    >
      <template #extra="{ slotId, label, value }">
        <AlertSeconds
          v-if="seconds?.[kindOf(slotId)]"
          :kind="kindOf(slotId)"
          :label="label"
          :saved="seconds[kindOf(slotId)]"
          :silent="value === 'silent'"
        />
        <span v-else />
      </template>
      <template #actions="{ slotId, label }">
        <Button
          :label="t('alerts.test')"
          icon="pi pi-play"
          text
          :aria-label="t('alerts.testKind', { kind: label })"
          :disabled="testing"
          @click="test(kindOf(slotId))"
        />
      </template>
    </SoundSlots>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ALERT_KINDS, type AlertKind } from '../overlay/alerts/alerts'
import AlertSeconds from './AlertSeconds.vue'
import { ApiError, type Schemas, api, client } from './api'
import FullPage from './FullPage.vue'
import LoadFailed from './LoadFailed.vue'
import { errorToast, infoToast, successToast } from './toasts'
import { ALERT_AMOUNTS, isUnbuiltKind, simulateAlert, unbuiltKinds } from './simulate'
import SoundSlots from './SoundSlots.vue'

const { t } = useI18n()
const toast = useToast()
const KINDS = [...ALERT_KINDS, ...unbuiltKinds()]
const testing = ref(false)
const seconds = shallowRef<Record<string, Schemas['AlertSeconds']>>()
const secondsFailed = ref('')
const kindOf = (slot: string) => slot.slice('alert.'.length) as AlertKind
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code) : String(e))

async function loadSeconds() {
  try {
    seconds.value = await api(client.GET('/api/admin/alerts/seconds'))
    secondsFailed.value = ''
  } catch (e) {
    secondsFailed.value = message(e)
  }
}
void loadSeconds()

/** A simulated alert of `kind`: it goes through the presentation queue and is never recorded. */
async function test(kind: AlertKind) {
  if (isUnbuiltKind(kind)) return toast.add(infoToast(t('home.unbuilt')))
  testing.value = true
  try {
    await simulateAlert({ kind, amount: ALERT_AMOUNTS[kind] ?? null })
    toast.add(successToast(t('alerts.tested')))
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    testing.value = false
  }
}
</script>
