<template>
  <!-- 觀眾清單: every viewer with their roles and totals. Drawn ahead of its backend. -->
  <FullPage :status="t('viewers.summary', { n: TOTAL_VIEWERS, groups: groups.length })">
    <template #actions>
      <Button :label="t('viewers.history')" icon="pi pi-history" severity="secondary" @click="openHistory" />
      <Button :label="t('viewers.sync')" icon="pi pi-refresh" severity="secondary" @click="sync" />
    </template>
    <p v-if="syncNote" role="status" class="banner perm page">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>{{ t(`viewers.syncFailed.${syncNote}`) }}</span>
      <RouterLink v-if="syncNote === 'offline'" to="/settings/connections#twitch" class="p-button p-button-sm p-button-secondary">{{ t('services.connect') }}</RouterLink>
      <Button v-else :label="t('features.scopes.choose')" size="small" @click="grant" />
    </p>
    <ListBar>
    <form class="filters" :aria-label="t('viewers.search')" @submit.prevent="search">
      <div class="field grow">
        <label for="vw-name">{{ t('viewers.viewer') }}</label>
        <InputText id="vw-name" ref="box" v-model="name" :placeholder="t('viewers.viewerHint')" autocomplete="off" />
      </div>
      <div class="field">
        <label for="vw-role">{{ t('viewers.role') }}</label>
        <Select v-model="role" input-id="vw-role" :aria-label="t('viewers.role')" :options="roles" :filter="roles.length > 15" />
      </div>
      <div class="buttons">
        <Button type="submit" :label="t('viewers.searchButton')" icon="pi pi-search" />
      </div>
    </form>
    <TablePager compact :page="page" :size="size" :total="total" :sort="sort" :columns="sortColumns" @page="(n) => (page = n)" @size="resize" @sort="resort" />
    </ListBar>
    <div class="tbl-wrap">
      <template v-if="shown.length">
        <table class="fixed-cols table">
          <thead>
            <tr>
              <SortTh column="viewer" :sort="sort" @sort="resort">{{ t('viewers.viewer') }}</SortTh>
              <th scope="col">{{ t('viewers.role') }}</th>
              <SortTh column="checkins" first="desc" class="num" :sort="sort" @sort="resort">{{ t('viewers.checkins') }}</SortTh>
              <SortTh column="last_seen" first="desc" :sort="sort" @sort="resort">{{ t('viewers.lastSeen') }}</SortTh>
              <th scope="col"><span class="sr-only">{{ t('viewers.details') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="v in rows" :key="v.login">
              <td :data-label="t('viewers.viewer')">
                <span class="who"><ViewerAvatar :name="v.test ? t('viewers.roles.test') : v.name" :color="v.color" />{{ v.name }} <small class="muted">{{ v.login }}</small></span>
              </td>
              <td :data-label="t('viewers.role')">
                <span class="roles">
                  <RoleChip v-if="v.twitch" :kind="v.twitch" :name="t(`viewers.roles.${v.twitch}`)" />
                  <RoleChip v-for="g in v.groups.slice(0, 4)" :key="g.name" :name="g.name" :color="g.color" />
                  <span v-if="v.groups.length > 4" class="more-roles" :title="formatList(v.groups.slice(4).map((g) => g.name))"><span aria-hidden="true">+{{ v.groups.length - 4 }}</span><span class="sr-only">{{ t('viewers.moreRoles', { n: v.groups.length - 4 }) }}</span></span>
                  <RoleChip v-if="v.test" kind="test" :name="t('viewers.roles.test')" />
                </span>
              </td>
              <td :data-label="t('viewers.checkins')" class="num">{{ v.checkins }}</td>
              <td :data-label="t('viewers.lastSeen')" class="muted">{{ v.lastSeen }}</td>
              <td class="end"><Button :label="t('viewers.details')" text size="small" data-details :aria-label="t('viewers.detailsLabel', { name: v.name })" @click="dialog?.open(v)" /></td>
            </tr>
          </tbody>
        </table>
      </template>
      <p v-else class="none muted">{{ t('viewers.noMatch') }}</p>
    </div>
    <ViewerDialog ref="dialog" @removed="afterRemoved" />
    <AppDialog ref="history" class="sheet history" aria-labelledby="vw-history" @close="historyOpen = false">
      <h2 id="vw-history">{{ t('viewers.history') }}</h2>
      <AuditList v-if="historyOpen" class="history-list" :entries="audit" named />
      <div class="sheet-actions history-actions">
        <Button :label="t('viewers.close')" severity="secondary" autofocus @click="history?.close()" />
      </div>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { formatList } from '../../../src/format'
import { useRouter } from 'vue-router'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { FEATURES } from '../../../src/admin/features'
import SortTh from '../../../src/admin/SortTh.vue'
import { PROTO_PAGE_SIZE } from '../shell/pageSizes'
import TablePager from '../shell/TablePager.vue'
import ListBar from '../shell/ListBar.vue'
import { type SortColumn, type TableSort } from '../../../src/admin/tableSort'
import FullPage from '../../../src/admin/FullPage.vue'
import { missingScopes, requestScopes } from '../../../src/admin/scopes'
import { servicesDown } from '../../../src/admin/status'
import { successToast } from '../../../src/admin/toasts'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'
import AuditList from './AuditList.vue'
import RoleChip from './RoleChip.vue'
import { TOTAL_VIEWERS, type Viewer, audit, groups, viewers } from './store'
import ViewerDialog from './ViewerDialog.vue'
import { many } from '../../many'

const { t } = useI18n()
const toast = useToast()
const router = useRouter()
const dialog = ref<InstanceType<typeof ViewerDialog>>()
const history = ref<InstanceType<typeof AppDialog>>()
const box = ref<{ $el: HTMLElement }>()

const all = computed(() => t('viewers.roles.all'))
const roles = computed(() => [all.value, t('viewers.roles.broadcaster'), t('viewers.roles.subscriber'), t('viewers.roles.moderator'), t('viewers.roles.vip'), ...groups.map((g) => g.name), t('viewers.roles.test')])
const rolesOf = (v: Viewer) => [...(v.twitch ? [t(`viewers.roles.${v.twitch}`)] : []), ...v.groups.map((g) => g.name), ...(v.test ? [t('viewers.roles.test')] : [])]

const name = ref('')
const role = ref(all.value)
// The list follows 搜尋, not each keystroke.
const applied = ref({ name: '', role: all.value })
// The demo list holds a few rows; the pages only count the 312 viewers. A search narrows it to the demo rows that match.
const total = computed(() => (applied.value.name || applied.value.role !== all.value ? shown.value.length : TOTAL_VIEWERS))
const page = ref(0)
const size = ref(PROTO_PAGE_SIZE)
type ViewerSort = TableSort<'last_seen' | 'viewer' | 'checkins'>
const sort = shallowRef<ViewerSort>({ by: 'last_seen', order: 'desc' })
const sortColumns = computed((): SortColumn<ViewerSort['by']>[] => [
  { value: 'viewer', label: t('viewers.viewer'), first: 'asc' },
  { value: 'checkins', label: t('viewers.checkins'), first: 'desc' },
  { value: 'last_seen', label: t('viewers.lastSeen'), first: 'desc' },
])
function resort(to: ViewerSort) {
  sort.value = to
  page.value = 0
}
function resize(to: number) {
  size.value = to
  page.value = 0
}
const search = () => {
  applied.value = { name: name.value.trim().toLowerCase(), role: role.value }
  page.value = 0
}
const shown = computed(() => {
  const found = viewers.filter((v) => `${v.name} ${v.login}`.toLowerCase().includes(applied.value.name) && (applied.value.role === all.value || rolesOf(v).includes(applied.value.role)))
  // The store lists the most recently seen first.
  if (sort.value.by === 'last_seen') return sort.value.order === 'desc' ? found : found.reverse()
  const way = sort.value.order === 'asc' ? 1 : -1
  return found.sort((a, b) => way * (sort.value.by === 'checkins' ? a.checkins - b.checkins : a.name.localeCompare(b.name)))
})

// Only `?many` has more viewers than a page holds.
const rows = computed(() => (many ? shown.value.slice(page.value * size.value, (page.value + 1) * size.value) : shown.value))

const syncNote = ref<'offline' | 'scopes'>()
const feature = FEATURES.find((f) => f.id === 'viewers')!
function sync() {
  syncNote.value = servicesDown.twitch ? 'offline' : missingScopes(feature).length ? 'scopes' : undefined
  if (!syncNote.value) toast.add(successToast(t('viewers.synced', { n: TOTAL_VIEWERS })))
}
const grant = () => requestScopes(missingScopes(feature), router)

const historyOpen = ref(false)
async function openHistory() {
  historyOpen.value = true
  await nextTick()
  history.value?.open()
}
async function afterRemoved() {
  await nextTick()
  ;(document.querySelector<HTMLElement>('[data-details]') ?? box.value?.$el)?.focus()
}
</script>

<style scoped>

.end {
  text-align: end;
}

.muted {
  color: var(--p-text-muted-color);
}

.who {
  --avatar-size: 1.75rem;
  display: inline-flex;
  align-items: center;
  gap: 0.5rem;
}

.more-roles {
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
  font-weight: 400;
  white-space: nowrap;
}

.roles {
  display: inline-flex;
  flex-wrap: wrap;
  gap: 0.25rem;
}

.none {
  margin: 0;
  padding: 1rem;
}

/* A narrow page: name and roles on one line, the labelled numbers on the next; the filters one under another. */
@container view (max-width: 45rem) {
  .filters {
    flex-direction: column;
    align-items: stretch;
  }

  .filters .field {
    flex: none;
    max-width: none;
  }

  .table.table tbody tr {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0.25rem 0.75rem;
  }

  .table.table tbody tr::after {
    content: '';
    flex-basis: 100%;
    order: 1;
  }

  .table.table tbody tr > td {
    display: flex;
    flex-basis: auto;
    align-items: baseline;
    gap: 0.25rem;
    order: 2;
    text-align: start;
  }

  .table.table tbody tr > td:nth-child(-n + 2) {
    align-items: center;
    order: 0;
  }

  .table.table tbody tr > td:nth-child(-n + 2)::before {
    content: none;
  }

  .table.table tbody tr > td:last-child {
    margin-left: auto;
  }
}

/* Large text on a phone: 詳細 on its own line in every row, not only where the numbers leave no room. */
@container view (max-width: 17rem) {
  .table.table tbody tr > td:last-child {
    flex-basis: 100%;
    justify-content: flex-end;
  }
}

.history {
  width: min(40rem, calc(100vw - 2rem));
}

/* Up to a hundred lines: the list scrolls, so the close button stays in view. */
.history-list {
  max-height: min(24rem, 60dvh);
  overflow-y: auto;
}

.history-actions {
  display: flex;
  justify-content: flex-end;
  margin-top: 1rem;
}

.fixed-cols thead th:nth-child(3) {
  width: 7rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 7rem;
}

.fixed-cols thead th:nth-child(5) {
  width: 6rem;
}
</style>
