<template>
  <!-- YouTube 點播: viewers queue YouTube songs with !play. Drawn ahead of its backend (dev mode only). -->
  <FullPage>
    <div ref="root" class="requests">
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
        <!-- The overlay is not built: the chip is the prototype's, with the way to OBS sources. -->
        <RouterLink class="when-video" to="/obs-sources">{{ t('musicRequests.videoOverlay') }} · {{ t('musicRequests.notAdded') }}</RouterLink>
        <span class="check">
          <Checkbox v-model="open" input-id="mr-open" binary />
          <label for="mr-open">{{ t('musicRequests.open') }}</label>
        </span>
        <Button data-settings :label="t('musicRequests.settings')" icon="pi pi-cog" severity="secondary" @click="toast.add(infoToast(t('musicRequests.settingsHint')))" />
      </div>
      <div class="tbl-wrap">
        <!-- A long queue shows its first rows and a way to the rest; its order is the queue's, so it is not paged. -->
        <ShownList v-if="preview && requests.length" v-slot="{ items }" more head-class="tbl-top" :items="requests" :label="t('musicRequests.search')" :text="(r) => `${r.title} ${r.viewer}`">
        <table class="table fixed-cols">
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
            <tr v-for="r in items" :key="r.title">
              <td data-label="#" class="num">
                <i v-if="r.playing" class="pi pi-play" :aria-label="t('musicRequests.playing')"></i>
                <template v-else>{{ requests.indexOf(r) + 1 }}</template>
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
                <Button v-if="r.playing" data-act="skip" :label="t('musicRequests.skip')" text size="small" @click="skip()" />
                <Button v-if="r.tooLong" data-act="add" :label="t('musicRequests.addAnyway')" text size="small" @click="addAnyway(r)" />
                <Button
                  v-if="!r.playing"
                  data-act="remove"
                  icon="pi pi-times"
                  severity="secondary"
                  text
                  size="small"
                  :aria-label="t(r.tooLong ? 'musicRequests.reject' : 'musicRequests.remove', { title: r.title })"
                  @click="remove(r)"
                />
              </td>
            </tr>
          </tbody>
        </table>
        </ShownList>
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
import { useToast } from 'openvue/usetoast'
import { nextTick, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import FullPage from '../../../src/admin/FullPage.vue'
import ShownList from '../shell/ShownList.vue'
import { infoToast } from '../../../src/admin/toasts'
import { grow, person, song } from '../../many'

const MODES = ['audio', 'video']

const { t } = useI18n()
const mode = ref('audio')
const open = ref(true)
const toast = useToast()
type Songs = typeof import('../../../src/admin/preview/songs')
const preview = shallowRef<Songs>()
const requests = ref<Songs['musicRequests']>([])
// Example data as the prototype's, in dev mode only (the literal check keeps it out of a release build).
if (import.meta.env.DEV) {
  void import('../../../src/admin/preview/songs').then((m) => {
    preview.value = m
    requests.value = grow(m.musicRequests.map((r) => ({ ...r })), Infinity, (i) => ({ title: `${song(i).title} - ${song(i).artist}`, viewer: person(i), length: '4:12', playing: false, tooLong: i % 7 === 3 }))
  })
}

// The button that was pressed leaves with its row. Focus goes to the same kind of button in the row that took its place
// (the one before when it was the last), never to a button that does something else; the settings button when none is left.
const root = ref<HTMLElement>()
const focusAct = (act: string, from: number) =>
  nextTick(() => {
    const acts = [...(root.value?.querySelectorAll<HTMLElement>(`[data-act="${act}"]`) ?? [])]
    const target = acts[from] ?? acts[acts.length - 1] ?? root.value?.querySelector<HTMLElement>('[data-settings]')
    target?.focus()
  })
function remove(r: Songs['musicRequests'][number]) {
  const at = requests.value.filter((o) => !o.playing).indexOf(r)
  requests.value = requests.value.filter((o) => o !== r)
  void focusAct('remove', at)
}
// The add-anyway button leaves with the pressed button: focus moves to the next row's one.
function addAnyway(r: Songs['musicRequests'][number]) {
  const at = requests.value.filter((o) => o.tooLong).indexOf(r)
  r.tooLong = false
  void focusAct('add', at)
}
// The next one that fits the length limit plays.
function skip() {
  requests.value = requests.value.filter((r) => !r.playing)
  const next = requests.value.find((r) => !r.tooLong)
  if (next) next.playing = true
  void focusAct('skip', 0)
}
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

.when-video {
  padding: 0.125rem 0.625rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  color: var(--p-surface-300);
  display: inline-flex;
  align-items: center;
  font-size: 1rem;
  text-decoration: none;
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

/* The prototype's narrow card reads from the top: the place (or ▷) at the left of the title, which takes the first line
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
