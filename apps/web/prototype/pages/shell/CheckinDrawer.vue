<template>
  <AppDrawer id="checkin" :title="title" full-page="/checkin">
    <template #actions>
      <ObsStatusLink overlay="/overlay/checkin/" />
    </template>
    <template #now>
      <!-- Redemptions that kept failing, with retry and skip as in 設定 › 功能 › 打卡; nothing while there are none. -->
      <CheckinOutbox :state="undefined" @error="failed" />
      <p v-if="today.state === 'failed'" role="alert">{{ t('checkin.page.loadFailed') }}</p>
      <p v-else-if="today.state === 'loading'">{{ t('app.loading') }}</p>
      <template v-else-if="today.state === 'ready'">
        <dl class="counts">
          <div><dt>{{ t('appBar.drawer.checkedIn') }}</dt><dd>{{ today.today.count }}</dd></div>
          <div><dt>{{ t('appBar.drawer.full') }}</dt><dd>{{ today.today.full_today }}</dd></div>
        </dl>
        <ul v-if="today.today.recent.length" class="recent-checkins">
          <li v-for="r in today.today.recent" :key="r.viewer_id">
            <ViewerAvatar class="avatar" :name="r.user_name" />
            <span class="who">{{ r.user_name }}</span>
            <span class="card">{{ r.stamps }}/{{ r.card_slots }}</span>
            <time :datetime="r.occurred_at">{{ formatTime(r.occurred_at) }}</time>
          </li>
        </ul>
      </template>
    </template>
    <template #after>
      <form @submit.prevent="sendCheckin">
        <p>{{ t('simulate.hint') }}</p>
        <label for="sim-checkin-user">{{ t('simulate.userName') }}</label>
        <InputText id="sim-checkin-user" v-model="simCheckin.userName" autocomplete="off" :maxlength="limits.simulate.nameMax" />
        <label for="sim-checkin-stamps">{{ t('simulate.stamps') }}</label>
        <InputNumber
          v-model="simCheckin.stamps"
          input-id="sim-checkin-stamps"
          :min="1"
          :max="limits.checkin.cardSlotsMax"
          :max-fraction-digits="0"
          :use-grouping="false"
          required
        />
        <Button type="submit" :label="t('simulate.sendCheckin')" icon="pi pi-send" :disabled="busy" />
      </form>
      <DrawerNotice />
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import InputText from 'openvue/inputtext'
import { reactive } from 'vue'
import { useI18n } from 'vue-i18n'
import limits from '../../../src/api/limits.json'
import type { Schemas } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import CheckinOutbox from '../../../src/admin/CheckinOutbox.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import { simulateCheckin } from '../../../src/admin/simulate'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'

defineProps<{ title: string; today: { state: 'loading' | 'failed' } | { state: 'ready'; today: Schemas['CheckinToday'] } }>()
const { t, locale } = useI18n()
const { busy, run, notify, failed } = useHomeDrawer()
const simCheckin = reactive({ userName: '', stamps: 3 as number | null })
const formatTime = (iso: string) => new Date(iso).toLocaleTimeString(locale.value, { timeStyle: 'short' })

const sendCheckin = () =>
  run(async () => {
    const { userName, stamps } = simCheckin
    await simulateCheckin({ userName, stamps: stamps ?? 0 })
    notify(t('simulate.checkinSent'), false)
  })
</script>

<style scoped>
.recent-checkins {
  display: grid;
  gap: 0.375rem;
  list-style: none;
  padding: 0;
  margin: 0;
}

.recent-checkins li {
  display: flex;
  align-items: center;
  gap: 0.625rem;
}

.avatar {
  --avatar-size: 1.75rem;
}

.who {
  min-width: 0;
  margin-right: auto;
  overflow-wrap: anywhere;
}

time {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.counts {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 0.5rem;
  margin: 0 0 0.75rem;
}

.counts dt {
  color: var(--p-text-muted-color);
}

.counts dd {
  margin: 0;
  font-size: 1.5rem;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.card {
  font-variant-numeric: tabular-nums;
}
</style>
