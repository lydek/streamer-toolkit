<template>
  <!-- Waiting redemptions of the toolkit's own rewards can be handled here; Twitch allows no others. -->
  <span v-if="record.status === 'unfulfilled' && own" class="actions">
    <template v-if="own.has(record.reward_id)">
      <template v-if="canManage">
        <Button :label="t(table ? 'redemption.fulfilShort' : 'redemption.fulfil')" :icon="table ? 'pi pi-check' : undefined" size="small" :severity="!table ? 'secondary' : undefined" :text="table" :disabled="busy" @click="secondPress($event) || emit('fulfil')" />
        <Button :label="t(table ? 'redemption.refundShort' : 'redemption.refund')" :icon="table ? 'pi pi-replay' : undefined" size="small" text :disabled="busy" @click="emit('refund')" />
      </template>
      <Button v-else :label="t('redemption.grant')" icon="pi pi-lock" size="small" text @click="emit('grant')" />
    </template>
    <span v-else-if="table" class="not-ours elsewhere" :title="t('redemption.notOurs')">{{ t('redemption.handleOnTwitch') }}</span>
    <i
      v-else
      class="pi pi-info-circle not-ours"
      tabindex="0"
      role="img"
      :title="t('redemption.notOurs')"
      :aria-label="t('redemption.notOurs')"
    />
  </span>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useI18n } from 'vue-i18n'
import { secondPress } from '../../../src/admin/page'
import type { RedemptionRecord } from '../../../src/admin/redemptions'

// One record's buttons; RedemptionList does what they ask.
/** `own`: the toolkit's own reward IDs, unknown until read (no buttons then). `table`: in the records table's cell. */
defineProps<{ record: RedemptionRecord; own?: Set<string>; canManage: boolean; busy: boolean; table?: boolean }>()
const emit = defineEmits<{ fulfil: []; refund: []; grant: [] }>()
const { t } = useI18n()
</script>

<style scoped>
.actions {
  display: inline-flex;
  gap: 0.25rem;
  margin-inline-start: auto;
  white-space: nowrap;
}

.not-ours {
  color: var(--p-text-muted-color);
}

.elsewhere {
  font-size: 0.8125rem;
}
</style>
