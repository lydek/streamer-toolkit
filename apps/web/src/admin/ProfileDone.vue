<template>
  <!-- What the last profile switch did, with 復原. -->
  <div v-if="profiles.done" class="pf-done" role="status">
    <i class="pi pi-check" aria-hidden="true"></i>
    <span>{{ summary(profiles.done, t) }}</span>
    <Button :label="t('profiles.undo')" text size="small" :disabled="profiles.busy" @click="undo" />
    <Button icon="pi pi-times" text rounded size="small" :aria-label="t('app.close')" @click="close" />
  </div>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError } from './api'
import { dismissDone, summary, undoSwitch, useProfiles } from './profiles'
import { errorToast } from './toasts'

const { t } = useI18n()
const toast = useToast()
const profiles = useProfiles()
const emit = defineEmits<{ closed: [] }>()

async function undo() {
  try {
    await undoSwitch()
    emit('closed')
  } catch (e) {
    toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
  }
}

function close() {
  dismissDone()
  emit('closed')
}
</script>

<style scoped>
.pf-done {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
  padding: 0.5rem 0.75rem;
  border-radius: 6px;
  background: color-mix(in srgb, var(--p-primary-color) 14%, var(--p-surface-900));
}

.pf-done > span {
  flex: 1 1 12rem;
  min-width: 0;
}
</style>
