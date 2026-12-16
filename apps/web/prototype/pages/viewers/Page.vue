<template>
  <!-- 觀眾清單: every viewer with their roles and totals. Drawn ahead of its backend. -->
  <FullPage :status="t('viewers.summary', { n: TOTAL_VIEWERS, groups: groups.length })">
    <template #actions>
      <Button :label="t('viewers.history')" icon="pi pi-history" severity="secondary" @click="openHistory" />
      <Button :label="t('viewers.sync')" icon="pi pi-refresh" severity="secondary" @click="sync" />
    </template>
    <form class="filters" :aria-label="t('viewers.search')" @submit.prevent="search">
      <div class="field grow">
        <label for="vw-name">{{ t('viewers.viewer') }}</label>
        <InputText id="vw-name" ref="box" v-model="name" :placeholder="t('viewers.viewerHint')" autocomplete="off" />
      </div>
      <div class="field">
        <label for="vw-role">{{ t('viewers.role') }}</label>
        <Select v-model="role" input-id="vw-role" :aria-label="t('viewers.role')" :options="roles" />
      </div>
      <div class="buttons">
        <Button type="submit" :label="t('viewers.searchButton')" icon="pi pi-search" />
      </div>
    </form>
    <p v-if="syncNote" role="status" class="banner perm page">
      <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
      <span>{{ t(`viewers.syncFailed.${syncNote}`) }}</span>
      <RouterLink v-if="syncNote === 'offline'" to="/settings/connections#twitch" class="p-button p-button-sm p-button-secondary">{{ t('services.connect') }}</RouterLink>
      <Button v-else :label="t('features.scopes.choose')" size="small" @click="grant" />
    </p>
    <div v-if="shown.length" class="pager">
      <span>{{ t('viewers.page', { page, n: pages }) }}</span>
      <Button :label="t('viewers.previous')" icon="pi pi-angle-left" text size="small" data-page="-1" :disabled="page <= 1" @click="go(-1)" />
      <Button :label="t('viewers.next')" icon="pi pi-angle-right" icon-pos="right" text size="small" data-page="1" :disabled="page >= pages" @click="go(1)" />
    </div>
    <div class="tbl-wrap">
      <template v-if="shown.length">
        <table class="table">
          <thead>
            <tr>
              <th scope="col">{{ t('viewers.viewer') }}</th>
              <th scope="col">{{ t('viewers.role') }}</th>
              <th scope="col" class="num">{{ t('viewers.checkins') }}</th>
              <th scope="col">{{ t('viewers.lastSeen') }}</th>
              <th scope="col"><span class="sr-only">{{ t('viewers.details') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="v in shown" :key="v.login">
              <td :data-label="t('viewers.viewer')">
                <span class="who"><ViewerAvatar :name="v.test ? t('viewers.roles.test') : v.name" :color="v.color" />{{ v.name }} <small class="muted">{{ v.login }}</small></span>
              </td>
              <td :data-label="t('viewers.role')">
                <span class="roles">
                  <RoleChip v-if="v.twitch" :kind="v.twitch" :name="t(`viewers.roles.${v.twitch}`)" />
                  <RoleChip v-for="g in v.groups" :key="g.name" :name="g.name" :color="g.color" />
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
    <AppDialog ref="history" class="sheet history" aria-labelledby="vw-history">
      <h2 id="vw-history">{{ t('viewers.history') }}</h2>
      <AuditList class="history-list" :entries="audit" named />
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
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import { useRouter } from 'vue-router'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { FEATURES } from '../../../src/admin/features'
import FullPage from '../../../src/admin/FullPage.vue'
import { missingScopes, requestScopes } from '../../../src/admin/scopes'
import { servicesDown } from '../../../src/admin/status'
import { successToast } from '../../../src/admin/toasts'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'
import AuditList from './AuditList.vue'
import RoleChip from './RoleChip.vue'
import { TOTAL_VIEWERS, type Viewer, audit, groups, viewers } from './store'
import ViewerDialog from './ViewerDialog.vue'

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
// The demo list holds a few rows; the pages only count (312 viewers, 50 to a page).
const PAGES = Math.ceil(TOTAL_VIEWERS / 50)
// A search narrows it to the demo rows that match: one page.
const pages = computed(() => (applied.value.name || applied.value.role !== all.value ? 1 : PAGES))
const page = ref(1)
async function go(by: number) {
  page.value += by
  await nextTick()
  // The button pressed is disabled at the first or last page: the other one takes the focus.
  const a = document.activeElement as HTMLButtonElement | null
  if (!a || a === document.body || a.disabled) document.querySelector<HTMLElement>(`[data-page="${-by}"]`)?.focus()
}
const search = () => {
  applied.value = { name: name.value.trim().toLowerCase(), role: role.value }
  page.value = 1
}
const shown = computed(() =>
  viewers.filter(
    (v) => `${v.name} ${v.login}`.toLowerCase().includes(applied.value.name) && (applied.value.role === all.value || rolesOf(v).includes(applied.value.role)),
  ),
)

const syncNote = ref<'offline' | 'scopes'>()
const feature = FEATURES.find((f) => f.id === 'viewers')!
function sync() {
  syncNote.value = servicesDown.twitch ? 'offline' : missingScopes(feature).length ? 'scopes' : undefined
  if (!syncNote.value) toast.add(successToast(t('viewers.synced', { n: TOTAL_VIEWERS })))
}
const grant = () => requestScopes(missingScopes(feature), router)

const openHistory = () => history.value?.open()
async function afterRemoved() {
  await nextTick()
  ;(document.querySelector<HTMLElement>('[data-details]') ?? box.value?.$el)?.focus()
}
</script>

<style scoped>
/* The pager sits above the table, so turning a page never needs a scroll to the table's end. */
.pager {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: flex-end;
  gap: 0.25rem 0.5rem;
  margin-block: 0.5rem;
}

.pager > span {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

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

/* A phone: 詳細 on its own line in every row, not only where the numbers leave no room. */
@container view (max-width: 28rem) {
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
</style>
