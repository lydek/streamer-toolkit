<template>
  <AppDrawer id="alerts" :title="title" full-page="/alerts">
    <template #actions>
      <!-- The latest alerts first, as the prototype; replay works as on 最近事件. -->
      <RecentAlerts compact :notify="notify" />
      <ObsStatusLink overlay="/overlay/alerts/" />
      <form @submit.prevent="sendAlert">
        <p>{{ t('simulate.hint') }}</p>
        <span id="sim-kind">{{ t('simulate.kind') }}</span>
        <SelectButton
          v-model="simAlert.kind"
          class="kinds"
          :class="{ more: KINDS.length > ALERT_KINDS.length }"
          :options="KINDS"
          :option-label="(k: AlertKind) => t(`alerts.kinds.${k}`)"
          :allow-empty="false"
          aria-labelledby="sim-kind"
        />
        <label for="sim-alert-user">{{ t('simulate.userName') }}</label>
        <InputText id="sim-alert-user" v-model="simAlert.userName" autocomplete="off" :maxlength="limits.simulate.nameMax" />
        <template v-if="simAlert.kind in AMOUNT_MAX">
          <label for="sim-amount">{{ t(`alerts.amount.${simAlert.kind}`) }}</label>
          <InputNumber
            v-model="simAlert.amount"
            input-id="sim-amount"
            :min="1"
            :max="AMOUNT_MAX[simAlert.kind]"
            :max-fraction-digits="0"
            :use-grouping="false"
            required
          />
        </template>
        <template v-if="simAlert.kind === 'resubscribe' || simAlert.kind === 'cheer'">
          <label for="sim-alert-message">{{ t('simulate.message') }}</label>
          <InputText id="sim-alert-message" v-model="simAlert.message" autocomplete="off" :maxlength="limits.chat.messageMax" />
        </template>
        <Button type="submit" :label="t('simulate.sendAlert')" icon="pi pi-send" :disabled="busy" />
      </form>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import SelectButton from 'openvue/selectbutton'
import { reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import limits from '../api/limits.json'
import { ALERT_KINDS, type AlertKind } from '../overlay/alerts/alerts'
import AppDrawer from './AppDrawer.vue'
import { useHomeDrawer } from './homeDrawer'
import ObsStatusLink from './ObsStatusLink.vue'
import RecentAlerts from './RecentAlerts.vue'
import { isUnbuiltKind, simulateAlert, unbuiltKinds } from './simulate'

defineProps<{ title: string }>()
const { t } = useI18n()
const { busy, run, notify } = useHomeDrawer()
// The design does not offer 共享聊天 here.
const KINDS = [...ALERT_KINDS, ...unbuiltKinds().filter((k) => (k as string) !== 'shared')]
// The kinds that take an amount.
const AMOUNT_MAX: Partial<Record<AlertKind, number>> = {
  resubscribe: limits.simulate.amountMax,
  gift: limits.simulate.giftMax,
  cheer: limits.simulate.amountMax,
  raid: limits.simulate.amountMax,
}
const simAlert = reactive({ kind: 'follow' as AlertKind, userName: '', amount: 5 as number | null, message: '' })

const sendAlert = () =>
  run(async () => {
    const { kind, userName, amount, message } = simAlert
    if (isUnbuiltKind(kind)) return notify(t('home.unbuilt'), false)
    await simulateAlert({ kind, userName, amount, message })
    notify(t('simulate.alertSent'), false)
  })
</script>

<style scoped>
/* Six kinds take two rows or more: equal columns that leave no empty place, so the lines between them meet. */
.kinds {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(6.5rem, 1fr));
}

/* Eight, with the ones not built yet (dev mode): two rows of four. */
.kinds.more {
  grid-template-columns: repeat(auto-fit, minmax(5.25rem, 1fr));
}

.kinds :deep(.p-togglebutton .p-togglebutton-content) {
  padding-inline: 0.25rem;
}
</style>
