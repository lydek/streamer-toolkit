<template>
  <!-- 每種事件: each alert kind's sound, with a test that plays the kind with the current template and sound. -->
  <FullPage tile="alerts" overlay="alerts">
    <LoadFailed v-if="secondsFailed" :message="secondsFailed" @retry="loadSeconds" />
    <SoundSlots
      built-in
      volumes
      layout="table"
      :extra-label="t('alerts.seconds.title')"
      :slots="KINDS.map((k) => ({ slot: `alert.${k}`, label: t(`alerts.kinds.${k}`) }))"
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
import { errorMessage } from '../../../src/i18n'
import { ALERT_KINDS, type AlertKind } from '../../../src/overlay/alerts/alerts'
import AlertSeconds from '../../../src/admin/AlertSeconds.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import FullPage from '../../../src/admin/FullPage.vue'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import { errorToast, infoToast, successToast } from '../../../src/admin/toasts'
import { ALERT_AMOUNTS, simulateAlert } from '../../../src/admin/simulate'
import SoundSlots from '../../../src/admin/SoundSlots.vue'

const { t } = useI18n()
const toast = useToast()
// The old prototype's three more kinds, which the Host does not have yet.
const KINDS = [...ALERT_KINDS, 'hypetrain', 'shared', 'charity'] as AlertKind[]
const seconds = shallowRef<Record<string, Schemas['AlertSeconds']>>()
const secondsFailed = ref('')
const testing = ref(false)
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

/** A simulated alert of `kind`: it goes through the presentation queue and is never recorded.
 * shortcut: the three kinds the Host does not know yet (hypetrain, shared, charity) only say they played; drop the branch when it does. */
async function test(kind: AlertKind) {
  testing.value = true
  try {
    if ((ALERT_KINDS as readonly string[]).includes(kind)) {
      await simulateAlert({ kind, amount: ALERT_AMOUNTS[kind] ?? null })
      toast.add(successToast(t('alerts.tested')))
    } else {
      toast.add(infoToast(t('alerts.testedFake', { kind: t(`alerts.kinds.${kind}`) })))
    }
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    testing.value = false
  }
}
</script>

<style scoped>
/* The old file's table: it stacks by the window's width, not the panel's. */
@media (min-width: 901px) {
  :deep(.volumes.extra .slot-head),
  :deep(.volumes.extra .slot-row) {
    display: grid;
    grid-template-columns: 6rem minmax(0, 11rem) minmax(11rem, 1fr) 10.5rem 5.5rem;
  }
}

@media (max-width: 900px) {
  :deep(.volumes.extra .slot-row) {
    grid-template-columns: minmax(0, 1fr);
  }

  :deep(.volumes.extra .slot-head) {
    display: none;
  }
}
</style>
