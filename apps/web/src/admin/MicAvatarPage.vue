<template>
  <!-- 虛擬形象 › 跳跳: the mic avatar that swaps images for talking, idle and AFK. Drawn ahead of its backend (dev mode only). -->
  <FullPage :status="t('avatar.mic.summary')">
    <div class="mic-avatar">
      <FormPanel>
        <FormRow :label="t('avatar.mic.device')" input-id="av-mic">
          <Select
            input-id="av-mic" :aria-label="t('avatar.mic.device')"
            :model-value="preview?.mic"
            :options="preview ? [preview.mic] : []"
            :placeholder="t('avatar.mic.noDevice')"
            disabled
          />
        </FormRow>
        <FormRow :label="t('avatar.mic.level')" label-id="av-level">
          <!-- No mic yet: the bar stays empty; the line marks the speaking threshold. -->
          <span class="meter" role="img" :aria-label="t('avatar.mic.levelNone')">
            <b :style="{ left: `${threshold}%` }"></b>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.threshold')" input-id="av-threshold">
          <span class="range">
            <input id="av-threshold" v-model.number="threshold" type="range" min="0" max="100" />
            <output for="av-threshold">{{ threshold }}%</output>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.highPass')" label-id="av-high-pass" end>
          <ToggleSwitch disabled aria-labelledby="av-high-pass" />
        </FormRow>
        <FormRow :label="t('avatar.mic.smoothing')" input-id="av-smoothing">
          <span class="range">
            <input id="av-smoothing" v-model.number="smoothing" type="range" min="0" max="100" />
            <output for="av-smoothing">{{ smoothing }}%</output>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.afk')" input-id="av-afk">
          <span class="unit-field">
            <InputNumber v-model="afk" input-id="av-afk" :min="0" :max="60" :max-fraction-digits="0" :use-grouping="false" />
            <span>{{ t('avatar.mic.afkUnit') }}</span>
          </span>
        </FormRow>
        <FormRow :label="t('avatar.mic.animation')" input-id="av-animation">
          <Select
            v-model="animation"
            input-id="av-animation" :aria-label="t('avatar.mic.animation')"
            :options="ANIMATIONS"
            :option-label="(a: string) => t(`avatar.mic.animations.${a}`)"
          />
        </FormRow>
      </FormPanel>
      <section class="tbl-wrap" aria-labelledby="av-sets">
        <div class="tbl-top">
          <h3 id="av-sets" class="tbl-head">{{ t('avatar.sets') }}</h3>
          <Button :label="t('avatar.addSet')" icon="pi pi-plus" severity="secondary" size="small" disabled />
        </div>
        <ul v-if="preview" class="list">
          <li v-for="s in preview.micSets" :key="s.name">
            <span class="grow">
              <span><b>{{ s.name }}</b> <Tag v-if="s.active" :value="t('avatar.inUse')" severity="success" /></span>
              <span class="muted">{{ t('avatar.images') }}</span>
            </span>
            <Button v-if="!s.active" :label="t('avatar.use')" text size="small" disabled />
          </li>
        </ul>
        <div v-else class="empty"><i class="pi pi-microphone" aria-hidden="true"></i><b>{{ t('avatar.noSets') }}</b></div>
      </section>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputNumber from 'openvue/inputnumber'
import Select from 'openvue/select'
import Tag from 'openvue/tag'
import ToggleSwitch from 'openvue/toggleswitch'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FormPanel from './FormPanel.vue'
import FormRow from './FormRow.vue'
import FullPage from './FullPage.vue'

const ANIMATIONS = ['bounce', 'fade', 'zoom', 'slide', 'cut']

const { t } = useI18n()
const threshold = ref(30)
const smoothing = ref(60)
const afk = ref(3)
const animation = ref('bounce')
const preview = shallowRef<typeof import('./preview/scene')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/scene').then((m) => (preview.value = m))
</script>

<style scoped>
.list {
  margin: 0;
  padding: 0;
  list-style: none;
}

.list > li {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 1rem;
  padding: 0.75rem;
  border-top: 1px solid var(--p-content-border-color);
}

.list .grow {
  display: grid;
  flex: 1 1 16rem;
  gap: 0.25rem;
  min-width: 0;
}

.muted {
  color: var(--p-text-muted-color);
}

.mic-avatar {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
  gap: 1rem;
  align-items: start;
  max-width: 90rem;
}

.mic-avatar .tbl-wrap {
  margin-top: 0;
}

.meter {
  position: relative;
  display: block;
  width: min(14rem, 100%);
  height: 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
}

.meter b {
  position: absolute;
  top: -0.25rem;
  bottom: -0.25rem;
  width: 2px;
  background: var(--p-text-muted-color);
}

.range {
  display: inline-flex;
  align-items: center;
  gap: 0.75rem;
}

.range input {
  width: min(14rem, 100%);
}
</style>
