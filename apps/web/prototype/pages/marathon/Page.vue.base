<template>
  <!-- 訂閱馬拉松: the marathon timer, with its own overlay. -->
  <FullPage tile="counter" overlay="marathon" :status="t('counter.marathon.summary')">
    <MarathonTimer :event="live.marathon" @error="report" />
  </FullPage>
</template>

<script setup lang="ts">
import { useToast } from 'openvue/usetoast'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError } from './api'
import FullPage from './FullPage.vue'
import { errorToast } from './toasts'
import { useLiveEvents } from './liveState'
import MarathonTimer from './MarathonTimer.vue'

const { t } = useI18n()
const toast = useToast()
const live = useLiveEvents()
const report = (e: unknown) =>
  toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
</script>
