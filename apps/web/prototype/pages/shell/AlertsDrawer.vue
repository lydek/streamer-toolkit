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
          :options="[...ALERT_KINDS, ...MORE_KINDS]"
          :option-label="kindName"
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
      <DrawerNotice />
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
import limits from '../../../src/api/limits.json'
import { ALERT_KINDS, type AlertKind } from '../../../src/overlay/alerts/alerts'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import RecentAlerts from '../../../src/admin/RecentAlerts.vue'
import { simulateAlert } from '../../../src/admin/simulate'

defineProps<{ title: string }>()
const { t } = useI18n()
const { busy, run, notify } = useHomeDrawer()
// The kinds that take an amount.
const AMOUNT_MAX: Partial<Record<AlertKind, number>> = {
  resubscribe: limits.simulate.amountMax,
  gift: limits.simulate.giftMax,
  cheer: limits.simulate.amountMax,
  raid: limits.simulate.amountMax,
}
// shortcut: drawn only, the Host cannot simulate these two yet; upgrade with the Host operation.
const MORE_KINDS = ['hypeTrain', 'charity'] as const
const kindName = (k: AlertKind) => t((MORE_KINDS as readonly string[]).includes(k) ? `appBar.drawer.${k}` : `alerts.kinds.${k}`)
const simAlert = reactive({ kind: 'follow' as AlertKind, userName: '', amount: 5 as number | null, message: '' })

const sendAlert = () =>
  run(async () => {
    const { kind, userName, amount, message } = simAlert
    if (!(MORE_KINDS as readonly string[]).includes(kind)) await simulateAlert({ kind, userName, amount, message })
    notify(t('simulate.alertSent'), false)
  })
</script>

<style scoped>
/* Eight kinds take two rows or more: equal columns, so the lines between them meet. */
.kinds {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(5.25rem, 1fr));
}

.kinds :deep(.p-togglebutton .p-togglebutton-content) {
  padding-inline: 0.25rem;
}
</style>
