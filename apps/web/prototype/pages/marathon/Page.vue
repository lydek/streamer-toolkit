<template>
  <!-- 訂閱馬拉松: the marathon timer, with its own overlay. -->
  <FullPage tile="counter" :status="t('counter.marathon.summary')">
    <MarathonTimer :event="live.marathon" @error="report" />
  </FullPage>
</template>

<script setup lang="ts">
import { useToast } from 'openvue/usetoast'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import { ApiError } from '../../../src/admin/api'
import FullPage from '../../../src/admin/FullPage.vue'
import { errorToast } from '../../../src/admin/toasts'
import { useLiveEvents } from '../../../src/admin/liveState'
import MarathonTimer from './MarathonTimer.vue'

const { t } = useI18n()
const toast = useToast()
const live = useLiveEvents()
const report = (e: unknown) =>
  toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
</script>
