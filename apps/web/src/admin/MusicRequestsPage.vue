<template>
  <!-- YouTube 點播: viewers queue YouTube songs with !play. Drawn ahead of its backend (dev mode only). -->
  <FullPage>
    <div class="requests">
      <div class="bar">
        <span class="note">{{ t('musicRequests.summary') }}</span>
        <SelectButton
          v-model="mode"
          class="push"
          :options="MODES"
          :option-label="(m: string) => t(`musicRequests.modes.${m}`)"
          :allow-empty="false"
          :aria-label="t('musicRequests.mode')"
        />
        <span class="check">
          <Checkbox input-id="mr-open" binary disabled />
          <label for="mr-open">{{ t('musicRequests.open') }}</label>
        </span>
        <Button :label="t('musicRequests.settings')" icon="pi pi-cog" severity="secondary" disabled />
      </div>
      <div class="tbl-wrap">
        <table v-if="preview" class="table fixed-cols">
          <thead>
            <tr>
              <th scope="col" class="num w-no">#</th>
              <th scope="col">{{ t('musicRequests.video') }}</th>
              <th scope="col" class="w-viewer">{{ t('musicRequests.viewer') }}</th>
              <th scope="col" class="num w-len">{{ t('musicRequests.length') }}</th>
              <th scope="col" class="w-act"><span class="sr-only">{{ t('musicRequests.actions') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="(r, i) in preview.musicRequests" :key="r.title">
              <td data-label="#" class="num">
                <i v-if="r.playing" class="pi pi-play" :aria-label="t('musicRequests.playing')"></i>
                <template v-else>{{ i + 1 }}</template>
              </td>
              <td :data-label="t('musicRequests.video')">
                <span class="title-cell">
                  <b>{{ r.title }}</b>
                  <Tag v-if="r.playing" :value="t('musicRequests.playing')" severity="success" />
                  <Tag v-if="r.tooLong" :value="t('musicRequests.tooLong', { n: preview.maxMinutes })" severity="danger" />
                </span>
              </td>
              <td :data-label="t('musicRequests.viewer')">@{{ r.viewer }}</td>
              <td :data-label="t('musicRequests.length')" class="num">{{ r.length }}</td>
              <td class="acts">
                <Button v-if="r.playing" :label="t('musicRequests.skip')" text size="small" disabled />
                <Button v-if="r.tooLong" :label="t('musicRequests.addAnyway')" text size="small" disabled />
                <Button
                  v-if="!r.playing"
                  icon="pi pi-times"
                  severity="secondary"
                  text
                  size="small"
                  :aria-label="t(r.tooLong ? 'musicRequests.reject' : 'musicRequests.remove', { title: r.title })"
                  disabled
                />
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
.w-no {
  width: 3.5rem;
}

.w-viewer {
  width: 9rem;
}

.w-len {
  width: 6rem;
}

.w-act {
  width: 9.5rem;
}

.requests {
  max-width: 72rem;
}

.bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.push {
  margin-left: auto;
}

.acts {
  text-align: end;
}

.title-cell {
  display: inline-flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25rem 0.5rem;
}

.check {
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
  font-size: 0.875rem;
}

/* A narrow page's card reads from the top: the place (or ▷) at the left of the title, which takes the first line
   without its column name; who asked and the length under it, the buttons at that line's end. */
@container view (max-width: 45rem) {
  .table.table.table tbody tr > td {
    align-self: start;
  }

  .tbl-wrap .table.table.table tbody tr {
    position: relative;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr) 8rem;
    padding-left: 2.75rem;
  }

  .table.table.table tbody tr > td.num:first-child {
    position: absolute;
    top: 0.625rem;
    left: 0.75rem;
    width: 1.5rem;
    grid-column: auto;
    text-align: center;
  }

  .table.table.table tbody tr > td:nth-child(2) {
    grid-column: 1 / -1;
  }

  .table.table.table tbody tr > :is(td.num:first-child, td:nth-child(2))::before {
    content: none;
  }

  .table.table.table tbody tr > td.acts {
    grid-column: 3;
    align-self: end;
  }
}

/* A small phone, or large text: the buttons take a line of their own, so who asked is not squeezed. */
@container view (max-width: 20rem) {
  .tbl-wrap .table.table.table tbody tr {
    grid-template-columns: minmax(0, 1.5fr) minmax(0, 1fr);
  }

  .table.table.table tbody tr > td.acts {
    grid-column: 1 / -1;
  }
}
</style>
