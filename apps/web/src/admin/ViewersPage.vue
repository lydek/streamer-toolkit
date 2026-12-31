<template>
  <!-- 觀眾清單: every viewer the toolkit has seen, with their Twitch roles and totals. It lists local data, so it
       works with Twitch down; only 同步 needs it. -->
  <FullPage without-twitch :status="status">
    <template #actions>
      <Button :label="t('viewers.history')" icon="pi pi-history" severity="secondary" @click="openHistory" />
      <Button :label="t('viewers.sync')" icon="pi pi-refresh" severity="secondary" :loading="syncing" @click="sync" />
    </template>
    <p v-if="note" role="status" class="banner perm page">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>{{ note.text }}</span>
      <RouterLink v-if="note.kind === 'offline'" to="/settings/connections#twitch" class="p-button p-button-sm p-button-secondary">{{ t('viewers.connect') }}</RouterLink>
      <Button v-else-if="note.kind === 'scopes'" :label="t('features.scopes.choose')" size="small" @click="grant" />
    </p>
    <ListBar>
      <form class="filters" :aria-label="t('viewers.search')" @submit.prevent="search">
        <div class="field grow">
          <label for="vw-name">{{ t('viewers.viewer') }}</label>
          <InputText id="vw-name" v-model="name" :placeholder="t('viewers.viewerHint')" autocomplete="off" />
        </div>
        <div class="field">
          <label for="vw-role">{{ t('viewers.role') }}</label>
          <Select v-model="role" input-id="vw-role" :aria-label="t('viewers.role')" :options="roles" option-label="label" option-value="value" :filter="roles.length > 15" reset-filter-on-hide />
        </div>
        <div class="buttons">
          <Button type="submit" :label="t('viewers.searchButton')" icon="pi pi-search" />
        </div>
      </form>
      <TablePager v-if="!failed && list" :page="page" :size="size" :total="list.matching" :sort="sort" :columns="sortColumns" @page="turn" @size="resize" @sort="resort" />
    </ListBar>
    <div ref="box" class="tbl-wrap" tabindex="-1">
      <LoadFailed v-if="failed" :message="failed" @retry="load" />
      <template v-else-if="list?.matching">
        <table class="fixed-cols table">
          <thead>
            <tr>
              <SortTh column="viewer" :sort="sort" @sort="resort">{{ t('viewers.viewer') }}</SortTh>
              <th scope="col">{{ t('viewers.role') }}</th>
              <SortTh v-if="list.show_checkins" column="checkins" first="desc" class="num" :sort="sort" @sort="resort">{{ t('viewers.checkins') }}</SortTh>
              <SortTh column="last_seen" first="desc" :sort="sort" @sort="resort">{{ t('viewers.lastSeen') }}</SortTh>
              <th scope="col"><span class="sr-only">{{ t('viewers.details') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="v in list.items" :key="v.twitch_user_id">
              <td :data-label="t('viewers.viewer')">
                <span class="who"><ViewerAvatar :name="v.display_name" :url="v.avatar_url ?? undefined" />{{ v.display_name }} <small class="muted">{{ v.login }}</small></span>
              </td>
              <td :data-label="t('viewers.role')">
                <span class="roles">
                  <RoleChip v-for="r in twitchRoles(v)" :key="r" :kind="r" :name="t(`viewers.roles.${r}`)" />
                  <RoleChip v-for="g in groupsOf(v).slice(0, 4)" :key="g.id" :name="g.name" :color="g.color" />
                  <span v-if="groupsOf(v).length > 4" class="more-roles" :title="formatList(groupsOf(v).slice(4).map((g) => g.name))"><span aria-hidden="true">+{{ groupsOf(v).length - 4 }}</span><span class="sr-only">{{ t('viewers.moreRoles', { n: groupsOf(v).length - 4 }) }}</span></span>
                  <RoleChip v-if="v.test" kind="test" :name="t('viewers.roles.test')" />
                </span>
              </td>
              <td v-if="list.show_checkins" :data-label="t('viewers.checkins')" class="num">{{ v.checkins }}</td>
              <td :data-label="t('viewers.lastSeen')" class="muted">{{ seenText(v.last_seen_at) }}</td>
              <td class="end"><Button :label="t('viewers.details')" text size="small" :aria-label="t('viewers.detailsLabel', { name: v.display_name })" @click="dialog?.open(v.twitch_user_id)" /></td>
            </tr>
          </tbody>
        </table>
      </template>
      <div v-else-if="list && !list.total" class="empty"><i class="pi pi-users" aria-hidden="true"></i><b>{{ t('viewers.empty') }}</b></div>
      <p v-else-if="list" class="none muted">{{ t('viewers.noMatch') }}</p>
    </div>
    <ViewerDialog ref="dialog" @changed="load" @removed="afterRemoved" />
    <AppDialog ref="historyEl" class="sheet history" aria-labelledby="vw-history">
      <h2 id="vw-history">{{ t('viewers.history') }}</h2>
      <ViewerHistory class="history-list" :entries="history" named />
      <div class="sheet-actions history-actions">
        <Button :label="t('viewers.close')" severity="secondary" autofocus @click="historyEl?.close()" />
      </div>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import { useToast } from 'openvue/usetoast'
import { computed, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import { errorMessage } from '../i18n'
import ListBar from './ListBar.vue'
import LoadFailed from './LoadFailed.vue'
import AppDialog from './AppDialog.vue'
import { ApiError, type Schemas, api, client } from './api'
import { dayText } from './chatLogView'
import { FEATURES } from './features'
import FullPage from './FullPage.vue'
import { keepFocus } from './page'
import RoleChip from './RoleChip.vue'
import SortTh from './SortTh.vue'
import TablePager from './TablePager.vue'
import { DEFAULT_PAGE_SIZE, type SortColumn, type TableSort, limitQuery, sortQuery } from './tableSort'
import { missingScopes, requestScopes } from './scopes'
import { servicesDown } from './status'
import { errorToast, successToast } from './toasts'
import ViewerAvatar from './ViewerAvatar.vue'
import ViewerDialog from './ViewerDialog.vue'
import ViewerHistory from './ViewerHistory.vue'
import { formatList } from '../format'

type ViewerSort = TableSort<'last_seen' | 'viewer' | 'checkins'>
/** The Host's own order. */
const DEFAULT_SORT: ViewerSort = { by: 'last_seen', order: 'desc' }
type Item = Schemas['ViewerListItem']
type Role = 'broadcaster' | 'moderator' | 'vip' | 'subscriber' | 'test'
/** The filter's value: `all`, a Twitch role or test accounts, or a custom group as `group:<id>`. Never empty: the Select shows nothing for ''. */
type Filter = Role | `group:${string}` | 'all'

const { t } = useI18n()
const toast = useToast()
const router = useRouter()
const feature = FEATURES.find((f) => f.id === 'viewers')!

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

const roles = computed(() => {
  const named = (value: Role | 'all') => ({ value: value as Filter, label: t(`viewers.roles.${value}`) })
  const groups = (list.value?.groups ?? []).map((g) => ({ value: `group:${g.id}` as Filter, label: g.name }))
  return [...(['all', 'broadcaster', 'subscriber', 'moderator', 'vip'] as const).map(named), ...groups, named('test')]
})
const groupsOf = (v: Item) => list.value?.groups?.filter((g) => v.group_ids.includes(g.id)) ?? []
const status = computed(() => {
  const read = list.value
  if (!read) return undefined
  return read.groups ? t('viewers.summaryGroups', { n: read.total, groups: read.groups.length }) : t('viewers.summary', { n: read.total })
})
const twitchRoles = (v: Item) => (['broadcaster', 'moderator', 'vip', 'subscriber'] as const).filter((r) => v[r])

/** 今天, `11/16` this year, `2025/11/16` before that. */
function seenText(at: string) {
  const d = new Date(at)
  const now = new Date()
  if (d.toDateString() === now.toDateString()) return t('viewers.today')
  return d.getFullYear() === now.getFullYear() ? dayText(at) : `${d.getFullYear()}/${dayText(at)}`
}

const name = ref('')
const role = ref<Filter>('all')
// The list follows 搜尋, not each keystroke.
const applied = ref<{ search: string; role: Filter }>({ search: '', role: 'all' })
// 0 for the first page.
const page = ref(0)
const size = ref(DEFAULT_PAGE_SIZE)
const sort = shallowRef(DEFAULT_SORT)
const list = shallowRef<Schemas['ViewerList']>()
const failed = ref('')
const pages = computed(() => Math.max(1, Math.ceil((list.value?.matching ?? 0) / size.value)))
const sortColumns = computed((): SortColumn<ViewerSort['by']>[] => [
  { value: 'viewer', label: t('viewers.viewer'), first: 'asc' },
  ...(list.value?.show_checkins ? [{ value: 'checkins' as const, label: t('viewers.checkins'), first: 'desc' as const }] : []),
  { value: 'last_seen', label: t('viewers.lastSeen'), first: 'desc' },
])

// Only the latest read counts: a slow one must not replace what a newer search shows.
let reads = 0
async function load() {
  const mine = ++reads
  const { search, role } = applied.value
  try {
    const read = await api(
      client.GET('/api/admin/viewers', {
        params: {
          query: {
            search: search || undefined,
            role: role !== 'all' && !role.startsWith('group:') ? (role as Role) : undefined,
            group: role.startsWith('group:') ? role.slice('group:'.length) : undefined,
            offset: page.value * size.value,
            limit: limitQuery(size.value),
            ...sortQuery(sort.value, DEFAULT_SORT),
          },
        },
      }),
    )
    if (mine !== reads) return
    list.value = read
    failed.value = ''
    // The viewers on the page are gone (deleted, or their role changed): back to the last page that has any.
    if (!read.items.length && read.matching && page.value >= pages.value) {
      page.value = pages.value - 1
      await load()
    }
  } catch (e) {
    if (mine === reads) failed.value = message(e)
  }
}

function search() {
  applied.value = { search: name.value.trim(), role: role.value }
  page.value = 0
  void load()
}

function turn(to: number) {
  page.value = to
  void load()
}

function resort(to: ViewerSort) {
  sort.value = to
  turn(0)
}

function resize(to: number) {
  size.value = to
  turn(0)
}

const note = ref<{ kind: 'offline' | 'scopes' | 'failed'; text: string }>()
const syncing = ref(false)
const scopesNote = () => ({ kind: 'scopes' as const, text: t('viewers.syncFailed.scopes') })

async function sync() {
  if (syncing.value) return
  if (servicesDown.twitch) return void (note.value = { kind: 'offline', text: t('viewers.syncFailed.offline') })
  if (missingScopes(feature).length) return void (note.value = scopesNote())
  note.value = undefined
  syncing.value = true
  try {
    const { viewers } = await api(client.POST('/api/admin/viewers/sync'))
    toast.add(successToast(t('viewers.synced', { n: viewers })))
    await load()
  } catch (e) {
    note.value = e instanceof ApiError && e.code === 'twitch.scope_required' ? scopesNote() : { kind: 'failed', text: t('viewers.syncFailed.failed', { reason: message(e) }) }
  } finally {
    syncing.value = false
  }
}

const grant = () => requestScopes(feature.scopes!, router).catch((e) => toast.add(errorToast(message(e))))

const dialog = ref<InstanceType<typeof ViewerDialog>>()
const historyEl = ref<InstanceType<typeof AppDialog>>()
const box = ref<HTMLElement>()
// The row whose 詳細 had the focus is gone.
async function afterRemoved() {
  await load()
  await keepFocus(() => box.value?.querySelector<HTMLElement>('tbody button') ?? box.value)
}
const history = shallowRef<Schemas['ViewerHistoryEntry'][]>([])
async function openHistory() {
  try {
    history.value = await api(client.GET('/api/admin/viewers/history'))
    historyEl.value?.open()
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

void load()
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
  /* A long login goes under the name instead of squeezing it to a letter a line. */
  flex-wrap: wrap;
  max-width: 100%;
  overflow-wrap: anywhere;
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

/* The numbers (without 打卡 when check-in is off) and 詳細. */
.fixed-cols thead th:nth-child(n + 3) {
  width: 7rem;
}
</style>
