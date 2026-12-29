<template>
  <!-- 打卡規則: how check-ins work (command, reward, slots, time zone, day change) and their sounds; beside them, how a
       check-in looks on stream with the rules as typed. -->
  <FullPage tile="checkin" overlay="checkin">
    <div class="split">
      <CheckinSettings ref="settings">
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
        <CardPreview />
      </section>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import { computed, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import CheckinSettings from '../../../src/admin/CheckinSettings.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import SoundSlots from '../../../src/admin/SoundSlots.vue'
import limits from '../../../src/api/limits.json'
import CardPreview from '../card-style/CardPreview.vue'
import { cardContent } from '../template-editor/store'

const { t } = useI18n()

type Preview = { loaded: boolean; command: string; allowed: string; reward: string | null; slots: number }
const settings = useTemplateRef<{ preview: Preview }>('settings')
const preview = computed(() => settings.value?.preview)
// A slots count still being typed, or out of range, keeps the last one that makes a card.
watch(
  () => preview.value?.slots,
  (n) => {
    if (n !== undefined && Number.isInteger(n) && n >= 1 && n <= limits.checkin.cardSlotsMax) cardContent.slots = n
  },
  { immediate: true },
)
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
