<template>
  <FullPage tile="redemption" :status="status">
    <p v-if="page?.failed_writes" role="alert" class="banner error page">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>{{ t('redemption.writeFailed', { n: page.failed_writes }) }}</span>
    </p>
    <!-- The filters fold behind this button; it stays in the bar with the pager, pinned on a wide window. -->
    <ListBar>
      <Button
        class="filters-toggle"
        :label="filtered ? t('redemption.filtersActive') : t('redemption.filtersToggle')"
        icon="pi pi-filter"
        severity="secondary"
        :aria-expanded="filtersOpen"
        aria-controls="redemption-filters"
        @click="filtersOpen = !filtersOpen"
      />
      <TablePager v-if="!failed && page" :page="pageIndex" :size="size" :total="page.total" :sort="sort" :columns="sortColumns" @page="turn" @size="resize" @sort="resort" />
      <form
        id="redemption-filters"
        class="filters"
        :class="{ open: filtersOpen }"
        :aria-label="t('redemption.filters')"
        @submit.prevent="apply"
      >
        <div class="field">
          <label for="rf-from">{{ t('redemption.from') }}</label>
          <InputText id="rf-from" v-model="form.from" type="date" />
        </div>
        <div class="field">
          <label for="rf-to">{{ t('redemption.to') }}</label>
          <InputText id="rf-to" v-model="form.to" type="date" />
        </div>
        <div class="field grow">
          <label for="rf-viewer">{{ t('redemption.viewer') }}</label>
          <InputText id="rf-viewer" v-model="form.viewer" autocomplete="off" />
        </div>
        <div class="field grow">
          <label for="rf-reward">{{ t('redemption.reward') }}</label>
          <InputText id="rf-reward" v-model="form.reward" autocomplete="off" />
        </div>
        <div class="field">
          <label id="rf-status-label">{{ t('redemption.statusLabel') }}</label>
          <Select
            v-model="statusPick"
            input-id="rf-status"
            :options="statusOptions"
            option-label="label"
            option-value="value"
            aria-labelledby="rf-status-label"
          />
        </div>
        <div class="buttons">
          <Button type="submit" :label="t('redemption.apply')" icon="pi pi-filter" />
          <Button type="button" :label="t('redemption.clear')" severity="secondary" text @click="clear" />
        </div>
      </form>
    </ListBar>

    <!-- Always in the DOM, so screen readers announce changes to the count. -->
    <p ref="total" role="status" tabindex="-1" :class="{ quiet: !filtered }">{{ page ? t('redemption.total', { n: page.total }) : '' }}</p>
    <LoadFailed v-if="failed" :message="failed" :retryable="!rejected" @retry="load" />
    <p v-else-if="!page">{{ t('app.loading') }}</p>
    <template v-else>
      <RedemptionList
        layout="table"
        :sort="sort"
        @sort="resort"
        :records="page.items"
        :view="view"
        :empty="filtered ? t('redemption.noMatch') : t('redemption.empty')"
        :empty-icon="filtered ? 'pi-filter-slash' : 'pi-gift'"
      >
        <template #empty>
          <Button v-if="filtered" :label="t('redemption.clear')" text @click="clearFromEmpty" />
          <span v-else>{{ t('redemption.emptyNote') }}</span>
        </template>
      </RedemptionList>
      <!-- A page emptied by a change (its records handled elsewhere) keeps a way back. -->
      <Button v-if="!page.items.length && pageIndex > 0" :label="t('redemption.previous')" icon="pi pi-angle-left" text @click="turn(pageIndex - 1)" />
    </template>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { computed, reactive, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../i18n'
import ListBar from './ListBar.vue'
import LoadFailed from './LoadFailed.vue'
import { ApiError, type Schemas, api, client } from './api'
import { useAppEventsState } from './appEvents'
import FullPage from './FullPage.vue'
import { useLiveEvents } from './liveState'
import RedemptionList from './RedemptionList.vue'
import { DEFAULT_SORT, type Filters, type RedemptionSort, type RedemptionStatus, SORT_COLUMNS, STATUSES, changesRecords, noFilters, redemptionQuery } from './redemptions'
import TablePager from './TablePager.vue'
import { DEFAULT_PAGE_SIZE, sortQuery } from './tableSort'
import { WS_RETRY_MS } from '../overlay/socket'

const { t } = useI18n()
const { pending } = useAppEventsState()
// Every waiting record of the toolkit's rewards, whatever the filters (the tabs' count).
const waiting = computed(() => pending.countOf(['/redemptions']))
// Every record, whatever the filters: the list's total while unfiltered, else read on its own.
const all = ref<number>()
const status = computed(() => {
  if (all.value === undefined) return waiting.value ? t('redemption.waiting', { n: waiting.value }) : undefined
  return waiting.value ? t('redemption.summary', { n: all.value, m: waiting.value }) : t('redemption.total', { n: all.value })
})

const form = reactive<Filters>(noFilters())
/** The filters of the list shown; the form applies on submit. */
const applied = ref<Filters>(noFilters())
const pageIndex = ref(0)
const size = ref(DEFAULT_PAGE_SIZE)
const sort = shallowRef(DEFAULT_SORT)
const sortColumns = computed(() => SORT_COLUMNS.map((c) => ({ ...c, label: t(`redemption.cols.${c.value}`) })))
const page = shallowRef<Schemas['RedemptionPage']>()
/** What `page` answers. */
const view = ref('')
const failed = ref('')
// A filter the Host refused is answered the same again: the streamer changes it instead.
const rejected = ref(false)
const filtersOpen = ref(false)
let request = 0

// OpenVue's Select shows null as nothing picked, so 全部 has a value of its own.
const ALL = 'all'
const statusPick = computed({
  get: () => form.status ?? ALL,
  set: (v: string) => (form.status = v === ALL ? null : (v as RedemptionStatus)),
})
const statusOptions = computed(() => [
  { label: t('redemption.allStatuses'), value: ALL },
  ...STATUSES.map((s) => ({ label: t(`redemption.status.${s}`), value: s })),
])
const filtered = computed(() => JSON.stringify(applied.value) !== JSON.stringify(noFilters()))

async function load() {
  const mine = ++request
  try {
    const unfiltered = !filtered.value
    const [result, count] = await Promise.all([
      api(client.GET('/api/admin/redemptions', { params: { query: { ...redemptionQuery(applied.value, pageIndex.value, size.value), ...sortQuery(sort.value, DEFAULT_SORT) } } })),
      unfiltered ? undefined : api(client.GET('/api/admin/redemptions', { params: { query: { limit: 1 } } })),
    ])
    // A slower earlier answer never replaces a newer one.
    if (mine !== request) return
    page.value = result
    // The newest read's answer, so the query as it is now.
    view.value = JSON.stringify([applied.value, pageIndex.value, size.value, sort.value])
    all.value = unfiltered ? result.total : count!.total
    failed.value = ''
    rejected.value = false
  } catch (e) {
    if (mine !== request) return
    rejected.value = e instanceof ApiError && e.code === 'redemption.invalid_filter'
    failed.value = e instanceof ApiError ? errorMessage(e.code) : t('redemption.loadFailed')
  }
}

function apply() {
  applied.value = { ...form }
  pageIndex.value = 0
  void load()
}

function clear() {
  Object.assign(form, noFilters())
  apply()
}

// The button goes with the empty state, so the keyboard lands on the new count instead of <body>.
const total = ref<HTMLElement>()
async function clearFromEmpty() {
  Object.assign(form, noFilters())
  applied.value = noFilters()
  pageIndex.value = 0
  await load()
  total.value?.focus()
}

function turn(to: number) {
  pageIndex.value = to
  void load()
}

function resort(to: RedemptionSort) {
  sort.value = to
  turn(0)
}

function resize(to: number) {
  size.value = to
  turn(0)
}

// Loaded right away, and again on every change and reconnect.
void load()
useLiveEvents(WS_RETRY_MS, (msg) => {
  if (changesRecords(msg)) void load()
})
</script>

<style scoped>
.field :deep(.p-inputtext),
.field :deep(.p-select) {
  min-width: 9rem;
  max-width: 100%;
}

.filters:not(.open) {
  display: none;
}

/* Open: the form takes the lines under the toggle and the pager. */
.filters.open {
  flex: 1 1 100%;
}

/* Without a filter the header's line shows the same count, so here it is only read out; a short window drops that line
   (FullPage.vue). */
@media (min-height: 760.02px) {
  .quiet {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
}

/* A narrow page: five fields would fill the screen, so they stack full width. */
@container view (max-width: 45rem) {
  .filters {
    flex-direction: column;
    align-items: stretch;
  }

  .grow {
    flex: none;
    max-width: none;
  }

  .field :deep(.p-inputtext),
  .field :deep(.p-select) {
    width: 100%;
  }
}
</style>
