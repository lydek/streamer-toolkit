<template>
  <!-- 打卡規則: how check-ins work (command, reward, slots, time zone, day change) and their sounds. -->
  <FullPage tile="checkin" overlay="checkin">
    <CheckinSettings @error="report">
      <template #sounds>
        <SoundSlots
          layout="rows"
          :slots="[
            { slot: 'checkin', label: t('sound.checkinNormal') },
            { slot: 'checkin.full', label: t('sound.checkinFull') },
          ]"
        />
      </template>
    </CheckinSettings>
  </FullPage>
</template>

<script setup lang="ts">
import { useToast } from 'openvue/usetoast'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError } from '../../../src/admin/api'
import CheckinSettings from '../../../src/admin/CheckinSettings.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { errorToast } from '../../../src/admin/toasts'
import SoundSlots from '../../../src/admin/SoundSlots.vue'

const { t } = useI18n()
const toast = useToast()
const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))
</script>
