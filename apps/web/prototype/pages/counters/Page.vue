<template>
  <!-- 計數器; 訂閱馬拉松 is its own page (MarathonPage.vue). -->
  <FullPage tile="counter" :status="t('counter.summary')">
    <div class="section">
      <!-- The two kinds of counter are tabs of this page; the row also holds the open tab's add button. -->
      <div class="tab-head">
        <div class="tab-row kinds">
          <button
            v-for="k in KINDS"
            :id="`counters-tab-${k.id}`"
            :key="k.id"
            type="button"
            :aria-current="tab === k.id || undefined"
            @click="tab = k.id"
          >
            {{ t(k.label) }}
          </button>
        </div>
        <div class="tab-end">
          <InputText
            v-if="searchable"
            v-show="tab === 'global'"
            v-model="query"
            class="search"
            type="search"
            autocomplete="off"
            :placeholder="t('counter.search')"
            :aria-label="t('counter.search')"
          />
          <!-- Where the counter overlay is in OBS (prototype). -->
          <ObsStatusLink v-show="tab === 'global'" label="計數器 Overlay" overlay="/overlay/counter/" />
          <Button
            v-show="tab === 'global'"
            ref="addCounterBtn"
            :label="t('counter.add')"
            icon="pi pi-plus"
            :aria-expanded="addingCounter"
            @click="toggleAddCounter"
          />
          <Button
            v-show="tab === 'viewers'"
            ref="addViewerBtn"
            :label="t('counter.viewers.add')"
            icon="pi pi-plus"
            :aria-expanded="addingViewer"
            @click="toggleAddViewer"
          />
        </div>
      </div>

      <section v-show="tab === 'global'" ref="globalPanel" class="section" aria-labelledby="counters-tab-global">
        <form v-show="addingCounter" class="add-panel" @submit.prevent="create">
          <div class="field">
            <label for="new-counter-name">{{ t('counter.name') }}</label>
            <InputText id="new-counter-name" ref="counterNameInput" v-model="newName" v-filled autocomplete="off" maxlength="100" />
          </div>
          <div class="field">
            <label for="new-counter-command">{{ t('counter.command') }}</label>
            <span class="command">
              <span aria-hidden="true">!</span>
              <InputText id="new-counter-command" v-model="newCommand" autocomplete="off" />
            </span>
          </div>
          <div class="form-actions">
            <Button type="submit" :label="t('counter.add')" icon="pi pi-plus" :disabled="busy" />
            <Button :label="t('counter.cancel')" text @click="closeAddCounter" />
          </div>
        </form>
        <LoadFailed v-if="failed" :message="failed" @retry="load" />
        <p v-else-if="!counters">{{ t('app.loading') }}</p>
        <div v-else-if="!counters.length" class="tbl-wrap">
          <div class="empty"><i class="pi pi-hashtag" aria-hidden="true"></i><b>{{ t('counter.empty') }}</b></div>
        </div>
        <div v-else-if="!matches.length" class="tbl-wrap">
          <div class="empty" role="status"><i class="pi pi-search" aria-hidden="true"></i><b>{{ t('counter.noMatch') }}</b></div>
        </div>
        <!-- Only the rows on screen are mounted, and those that were used: a row holds what is typed in it and the saves under way. -->
        <div v-show="counters?.length && matches.length">
          <ShownList ref="globalList" v-slot="{ items }" :items="matches" :find="q" :label="t('counter.search')" :text="(c) => `${c.name}\n${c.command}`">
            <ul class="ctr-list" @focusin="touch">
              <CounterRow
                v-for="{ c, on } in rowsFor(items)"
                :key="c.id"
                v-show="on"
                :data-id="c.id"
                :counter="c"
                :value="valueOf(c)"
                :on-saved="saved"
                @add="(d) => step(c, d)"
                @reset="reset(c)"
                :on-deleted="deleted"
                :on-error="report"
              />
            </ul>
          </ShownList>
        </div>
      </section>

      <section v-show="tab === 'viewers'" ref="viewerPanel" class="section" aria-labelledby="counters-tab-viewers">
        <form v-show="addingViewer" class="add-panel" @submit.prevent="createViewerCounter">
          <div class="field">
            <label for="new-viewer-counter-name">{{ t('counter.name') }}</label>
            <InputText id="new-viewer-counter-name" ref="viewerNameInput" v-model="newViewerName" v-filled autocomplete="off" maxlength="100" />
          </div>
          <div class="form-actions">
            <Button type="submit" :label="t('counter.viewers.add')" icon="pi pi-plus" :disabled="busy" />
            <Button :label="t('counter.cancel')" text @click="closeAddViewer" />
          </div>
        </form>
        <div v-if="viewerCounters" class="tbl-wrap viewer-wrap">
          <ShownList v-if="viewerCounters.length" ref="viewerList" v-slot="{ items }" :items="viewerCounters" head-class="tbl-top" :label="t('counter.viewers.searchCounters')" :text="(c) => c.name">
          <table class="table">
            <thead>
              <tr>
                <th scope="col">{{ t('counter.viewers.column') }}</th>
                <th scope="col" class="num">{{ t('counter.viewers.totalCol') }}</th>
                <th scope="col">{{ t('counter.viewers.top') }}</th>
                <th scope="col"><span class="sr-only">{{ t('screenTools.media.actions') }}</span></th>
              </tr>
            </thead>
            <ViewerCounterRow
              v-for="c in items"
              :key="c.id"
              :data-id="c.id"
              :counter="c"
              :on-changed="loadViewerCounters"
              :on-deleted="viewerCounterDeleted"
              :on-error="report"
            />
          </table>
          </ShownList>
          <div v-else class="empty"><i class="pi pi-hashtag" aria-hidden="true"></i><b>{{ t('counter.empty') }}</b></div>
        </div>
      </section>
    </div>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, reactive, ref, shallowRef, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import ShownList from '../../../src/admin/ShownList.vue'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import { stepCounter, resetCounter } from '../../../src/admin/counters'
import CounterRow from '../../../src/admin/CounterRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import ObsStatusLink from '../../../src/admin/ObsStatusLink.vue'
import { errorToast, successToast } from '../../../src/admin/toasts'
import { useLiveEvents } from '../../../src/admin/liveState'
import { keepFocus } from '../../../src/admin/page'
import ViewerCounterRow from '../../../src/admin/ViewerCounterRow.vue'
import { vFilled } from '../../../src/admin/validity'

const { t } = useI18n()
const toast = useToast()
const live = useLiveEvents()
const counters = shallowRef<Schemas['CounterBody'][]>()
const failed = ref('')
const newName = ref('')
const newCommand = ref('')
const busy = ref(false)
const addingCounter = ref(false)
const addCounterBtn = ref<{ $el: HTMLElement }>()
const counterNameInput = useTemplateRef<{ $el: HTMLElement }>('counterNameInput')
const viewerNameInput = useTemplateRef<{ $el: HTMLElement }>('viewerNameInput')

const globalList = useTemplateRef<{ reveal: (match: (c: { id: string }) => boolean) => void }>('globalList')
const viewerList = useTemplateRef<{ reveal: (match: (c: { id: string }) => boolean) => void }>('viewerList')
const viewerCounters = shallowRef<Schemas['ViewerCounterBody'][]>()
const newViewerName = ref('')
const addingViewer = ref(false)
const addViewerBtn = ref<{ $el: HTMLElement }>()

const KINDS = [
  { id: 'global', label: 'counter.heading' },
  { id: 'viewers', label: 'counter.viewers.heading' },
] as const
const tab = ref<(typeof KINDS)[number]['id']>('global')
const globalPanel = useTemplateRef<HTMLElement>('globalPanel')
const viewerPanel = useTemplateRef<HTMLElement>('viewerPanel')

/** Brings the row that was not in the list before an add into view, with the focus on its first button. */
async function showNew(before: { id: string }[] = [], after: { id: string }[] = [], panel: HTMLElement | null) {
  const added = after.find((c) => !before.some((b) => b.id === c.id))
  if (!added) return
  const list = panel === viewerPanel.value ? viewerList : globalList
  list.value?.reveal((c) => c.id === added.id)
  await nextTick()
  const row = [...(panel?.querySelectorAll<HTMLElement>('[data-id]') ?? [])].find((el) => el.dataset.id === added.id)
  row?.querySelector('button')?.focus({ preventScroll: true })
  row?.scrollIntoView?.({ block: 'center' })
}

// A long list shows its first rows with a way to more (ShownList), and can be searched.
const query = ref('')
const searchable = computed(() => (counters.value?.length ?? 0) > 15 || !!query.value)
const q = computed(() => (searchable.value ? query.value.trim().replace(/^!/, '').toLowerCase() : ''))
const matches = computed(() =>
  (counters.value ?? []).filter((c) => !q.value || [c.name, c.command].some((s) => s.toLowerCase().includes(q.value))),
)
const touched = reactive(new Set<string>())
/** The rows to mount: those on screen, and the used ones off it, which stay hidden. */
function rowsFor(items: Schemas['CounterBody'][]) {
  const on = new Set(items.map((c) => c.id))
  return (counters.value ?? []).filter((c) => on.has(c.id) || touched.has(c.id)).map((c) => ({ c, on: on.has(c.id) }))
}
function touch(e: FocusEvent) {
  const id = (e.target as Element).closest<HTMLElement>('[data-id]')?.dataset.id
  if (id) touched.add(id)
}
const saved = (c: Schemas['CounterBody']) => (counters.value = counters.value?.map((x) => (x.id === c.id ? c : x)))
const report = (e: unknown) =>
  toast.add(errorToast(e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)))
// Chat commands change values without this page asking; the live values are the newest.
const valueOf = (c: Schemas['CounterBody']) => live.value.counters?.find((v) => v.id === c.id)?.value ?? c.value
// A rename is saved in its row only, so the live list holds the name the viewers see.
const nameOf = (c: Schemas['CounterBody']) => live.value.counters?.find((v) => v.id === c.id)?.name ?? c.name

async function toggleAddCounter() {
  addingCounter.value = !addingCounter.value
  if (addingCounter.value) {
    await nextTick()
    counterNameInput.value?.$el.focus()
  }
}

async function closeAddCounter() {
  addingCounter.value = false
  await nextTick()
  addCounterBtn.value?.$el.focus()
}

async function toggleAddViewer() {
  addingViewer.value = !addingViewer.value
  if (addingViewer.value) {
    await nextTick()
    viewerNameInput.value?.$el.focus()
  }
}

async function closeAddViewer() {
  addingViewer.value = false
  await nextTick()
  addViewerBtn.value?.$el.focus()
}

async function load() {
  try {
    counters.value = await api(client.GET('/api/admin/counters'))
    failed.value = ''
  } catch (e) {
    failed.value = e instanceof ApiError ? errorMessage(e.code) : t('counter.loadFailed')
  }
}

async function create() {
  busy.value = true
  try {
    await api(
      client.POST('/api/admin/counters', {
        body: { name: newName.value, command: newCommand.value.trim().replace(/^!/, ''), allowed: 'moderator', per_stream: false },
      }),
    )
    newName.value = ''
    newCommand.value = ''
    addingCounter.value = false
    query.value = ''
    const before = counters.value
    await load()
    await showNew(before, counters.value, globalPanel.value)
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

async function loadViewerCounters() {
  try {
    viewerCounters.value = await api(client.GET('/api/admin/counters/viewers'))
  } catch (e) {
    report(e)
  }
}

async function createViewerCounter() {
  busy.value = true
  try {
    await api(client.POST('/api/admin/counters/viewers', { body: { name: newViewerName.value } }))
    newViewerName.value = ''
    addingViewer.value = false
    const before = viewerCounters.value
    await loadViewerCounters()
    await showNew(before, viewerCounters.value, viewerPanel.value)
  } catch (e) {
    report(e)
  } finally {
    busy.value = false
  }
}

async function viewerCounterDeleted(c: Schemas['ViewerCounterBody']) {
  toast.add(successToast(t('counter.deleted', { name: c.name })))
  await loadViewerCounters()
  await keepFocus(() => addViewerBtn.value?.$el)
}

const step = (c: Schemas['CounterBody'], delta: 1 | -1) => stepCounter(c.id, delta).catch(report)
function reset(c: Schemas['CounterBody']) {
  const before = valueOf(c)
  return resetCounter(c.id)
    .then(() => toast.add(successToast(t('counter.resetDone', { name: nameOf(c), value: before }))))
    .catch(report)
}

async function deleted(c: Schemas['CounterBody']) {
  toast.add(successToast(t('counter.deleted', { name: nameOf(c) })))
  await load()
  // The deleted card took the focused button with it.
  await keepFocus(() => addCounterBtn.value?.$el)
}

void load()
void loadViewerCounters()
</script>

<style scoped>
.section {
  display: flex;
  flex-direction: column;
  gap: 0.75rem;
}

/* The line under the tabs runs on under the buttons; they wrap below the tabs when they do not fit. */
.tab-head {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.5rem 0.75rem;
  border-bottom: 1px solid var(--p-surface-800);
}

.kinds {
  align-self: flex-end;
  max-width: 100%;
  border-bottom: 0;
}

.kinds > * {
  flex: 0 1 auto;
  white-space: normal;
}

.tab-end {
  display: flex;
  flex-wrap: wrap;
  /* Its own width, not what the tabs leave: with little room it goes under them, not into a sliver. */
  flex: 1 1 auto;
  min-width: 0;
  align-items: center;
  justify-content: flex-end;
  gap: 0.5rem 0.75rem;
  padding-bottom: 0.375rem;
}

.ctr-list {
  list-style: none;
  padding: 0;
  margin: 0;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.search {
  flex: 0 1 14rem;
  min-width: 0;
  max-width: 100%;
}

.tab-end > * {
  max-width: 100%;
}

.viewer-wrap {
  margin-top: 0;
}

.add-panel {
  align-self: flex-end;
  flex-direction: row;
  flex-wrap: wrap;
  align-items: flex-end;
  gap: 0.75rem 1rem;
  padding: 0.875rem 1rem;
  border-radius: 6px;
  background: var(--p-surface-900);
}

.field {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
}

.command,
.form-actions {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}

.num {
  text-align: right;
  font-variant-numeric: tabular-nums;
}
</style>
