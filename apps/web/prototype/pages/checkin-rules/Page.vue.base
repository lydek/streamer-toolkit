<template>
  <!-- 打卡規則: how check-ins work (command, reward, slots, time zone, day change) and their sounds; beside them, how a
       check-in looks on stream with the rules as typed. -->
  <FullPage tile="checkin" overlay="checkin">
    <div class="split">
      <CheckinSettings ref="settings" @error="report">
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
      <section v-if="preview?.loaded" class="rules-preview" aria-labelledby="rules-preview-h">
        <h2 id="rules-preview-h" class="sr-only">{{ t('checkinRules.preview') }}</h2>
        <!-- The two ways in: the chat command, and the channel points reward when one is set. -->
        <ol class="chat" :aria-label="t('checkinRules.chat')">
          <li v-if="preview.command">
            <b class="who">{{ t('checkinRules.chatter') }}</b>
            <span v-if="preview.allowed !== 'everyone'" class="badge">{{ t(`commands.allowed.${preview.allowed}`) }}</span>
            <span>!{{ preview.command }}</span>
          </li>
          <li v-if="preview.reward" class="redeem">
            <i class="pi pi-gift" aria-hidden="true"></i>
            <span>{{ t('checkinRules.redeemed', { name: t('checkinRules.redeemer'), reward: preview.reward }) }}</span>
          </li>
        </ol>
        <CardPreview v-if="style" :style="style" :slots="slotsShown" />
      </section>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import { useToast } from 'openvue/usetoast'
import { computed, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import CardPreview from './CardPreview.vue'
import CheckinSettings from './CheckinSettings.vue'
import FullPage from './FullPage.vue'
import { errorToast } from './toasts'
import SoundSlots from './SoundSlots.vue'
import limits from '../api/limits.json'

const { t } = useI18n()
const toast = useToast()
const report = (e: unknown) => toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code) : String(e)))

const settings = useTemplateRef<InstanceType<typeof CheckinSettings>>('settings')
const preview = computed(() => settings.value?.preview)
// A slots count still being typed, or out of range, keeps the last one that makes a card.
const slotsShown = ref(10)
watch(
  () => preview.value?.slots,
  (n) => {
    if (n !== undefined && Number.isInteger(n) && n >= 1 && n <= limits.checkin.cardSlotsMax) slotsShown.value = n
  },
  { immediate: true },
)
// The card as 卡片樣式 has it, which is what OBS draws; without it only the chat lines show.
const style = shallowRef<Schemas['CardStyleBody']>()
api(client.GET('/api/admin/checkin/card-style'))
  .then((s) => (style.value = s))
  .catch(() => {})
</script>

<style scoped>
.split {
  display: grid;
  grid-template-columns: minmax(0, 36rem);
  gap: 1rem;
  align-items: start;
}

/* The form, then the preview beside it once there is room for both. */
@container view (min-width: 60.02rem) {
  .split {
    grid-template-columns: minmax(0, 36rem) minmax(0, 1fr);
  }
}

.rules-preview {
  display: grid;
  gap: 0.75rem;
  margin-top: 0.75rem;
  min-width: 0;
}

.chat {
  display: grid;
  gap: 0.375rem;
  margin: 0;
  padding: 0.75rem 1rem;
  list-style: none;
  border-radius: 6px;
  background: var(--p-surface-900);
}

/* Neither way in is set up. */
.chat:empty {
  display: none;
}

.chat li {
  display: flex;
  flex-wrap: wrap;
  align-items: baseline;
  gap: 0.375rem;
  overflow-wrap: anywhere;
}

.who {
  color: var(--p-primary-color);
}

.badge {
  padding: 0 0.375rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  font-size: 0.75rem;
}

.redeem {
  color: var(--p-text-muted-color);
}
</style>
