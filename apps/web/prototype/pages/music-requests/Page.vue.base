<template>
  <!-- YouTube 點播: viewers queue YouTube songs with !play. Drawn ahead of its backend (dev mode only). -->
  <FullPage :intro="t('musicRequests.summary')">
    <div class="requests">
      <div class="bar">
        <SelectButton
          v-model="mode"
          :options="MODES"
          :option-label="(m: string) => t(`musicRequests.modes.${m}`)"
          :allow-empty="false"
          :aria-label="t('musicRequests.mode')"
        />
        <span class="check">
          <Checkbox input-id="mr-open" binary disabled />
          <label for="mr-open">{{ t('musicRequests.open') }}</label>
        </span>
        <Button class="push" :label="t('musicRequests.settings')" severity="secondary" disabled />
      </div>
      <div class="tbl-wrap">
        <table v-if="preview" class="table">
          <thead>
            <tr>
              <th scope="col" class="num">#</th>
              <th scope="col">{{ t('musicRequests.video') }}</th>
              <th scope="col">{{ t('musicRequests.viewer') }}</th>
              <th scope="col" class="num">{{ t('musicRequests.length') }}</th>
              <th scope="col"><span class="sr-only">{{ t('musicRequests.actions') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(r, i) in preview.musicRequests" :key="r.title">
              <td data-label="#" class="num">
                <i v-if="r.playing" class="pi pi-play" :aria-label="t('musicRequests.playing')"></i>
                <template v-else>{{ i + 1 }}</template>
              </td>
              <td :data-label="t('musicRequests.video')">
                {{ r.title }}
                <Tag v-if="r.playing" :value="t('musicRequests.playing')" severity="success" />
                <Tag v-if="r.tooLong" :value="t('musicRequests.tooLong', { n: preview.maxMinutes })" severity="warn" />
              </td>
              <td :data-label="t('musicRequests.viewer')">@{{ r.viewer }}</td>
              <td :data-label="t('musicRequests.length')" class="num">{{ r.length }}</td>
              <td class="acts">
                <Button v-if="r.playing" :label="t('musicRequests.skip')" text size="small" disabled />
                <Button v-if="r.tooLong" :label="t('musicRequests.addAnyway')" text size="small" disabled />
              </td>
            </tr>
          </tbody>
        </table>
        <div v-else class="empty"><i class="pi pi-youtube" aria-hidden="true"></i><b>{{ t('musicRequests.empty') }}</b></div>
        <div class="tbl-foot">
          <span class="note">{{ t('musicRequests.rules') }}</span>
        </div>
      </div>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import SelectButton from 'openvue/selectbutton'
import Tag from 'openvue/tag'
import { ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from './FullPage.vue'

const MODES = ['audio', 'video']

const { t } = useI18n()
const mode = ref('audio')
const preview = shallowRef<typeof import('./preview/songs')>()
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) void import('./preview/songs').then((m) => (preview.value = m))
</script>

<style scoped>
.requests {
  max-width: 72rem;
}

.bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.75rem 1.5rem;
}

.acts {
  text-align: end;
}

.push {
  margin-left: auto;
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}
</style>
