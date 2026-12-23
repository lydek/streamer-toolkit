<template>
  <tbody class="viewer-counter">
    <tr>
      <th scope="row" :data-label="t('counter.viewers.column')">
        <b>{{ name.value.value }}</b>
      </th>
      <td :data-label="t('counter.viewers.totalCol')" class="num">
        <span>{{ counter.total }}</span>
        <span class="sr-only">{{ t('counter.viewers.total', { n: counter.total }) }}</span>
      </td>
      <td :data-label="t('counter.viewers.top')" class="top">
        {{ counter.top.length ? counter.top.map((v) => `${v.display_name} ${v.value}`).join(' · ') : t('counter.viewers.none') }}
      </td>
      <td class="end">
        <span class="row-actions">
          <Button
            ref="searchButton"
            icon="pi pi-search"
            text
            size="small"
            :aria-label="t('app.labelled', { label: t('counter.viewers.search'), value: name.value.value })"
            :aria-expanded="searching"
            :aria-controls="`viewer-detail-${counter.id}`"
            @click="toggleSearch"
          />
          <Button
            :label="t(all ? 'counter.viewers.hideAll' : 'counter.viewers.showAll')"
            text
            :aria-expanded="!!all"
            :aria-controls="`viewer-detail-${counter.id}`"
            @click="toggleAll"
          />
          <Button
            icon="pi pi-pencil"
            text
            size="small"
            :aria-label="t('counter.editFor', { name: name.value.value })"
            :aria-expanded="editing"
            :aria-controls="`viewer-detail-${counter.id}`"
            @click="toggleEdit"
          />
          <Button
            ref="deleteButton"
            icon="pi pi-trash"
            severity="danger"
            text
            size="small"
            :aria-label="t('app.labelled', { label: t('counter.delete'), value: name.value.value })"
            @click="ask"
          />
        </span>
      </td>
    </tr>

    <tr v-show="editing || searching || all || confirming" :id="`viewer-detail-${counter.id}`" class="detail-row">
      <td colspan="4">
        <div class="detail">
          <div v-if="editing" class="field">
            <label :for="`viewer-counter-name-${counter.id}`">{{ t('counter.name') }}</label>
            <InputText
              :id="`viewer-counter-name-${counter.id}`"
              ref="nameInput"
              v-model="name.value.value"
              autocomplete="off"
              :maxlength="limits.names.labelMax"
              @keydown.enter="name.commit()"
              @blur="name.commit()"
            />
          </div>

          <div v-if="confirming" class="confirm" role="group" :aria-label="t('counter.delete')" @keydown.esc.prevent.stop="cancel">
            <p>{{ t('counter.viewers.deleteNote') }}</p>
            <div class="buttons">
              <Button :label="t('counter.confirmDelete')" severity="danger" :disabled="busy" @click="remove" />
              <Button ref="cancelButton" :label="t('counter.cancel')" text @click="cancel" />
            </div>
          </div>

          <div class="field">
            <label :for="`viewer-search-${counter.id}`">{{ t('counter.viewers.search') }}</label>
            <InputText :id="`viewer-search-${counter.id}`" ref="searchInput" v-model="query" type="search" autocomplete="off" @input="searchSoon" />
          </div>
          <p v-if="query.trim() && found && !shown.length" class="muted">{{ t('counter.viewers.noMatch') }}</p>
          <p v-else-if="rows && !shown.length" class="muted">{{ t('counter.viewers.none') }}</p>
          <!-- Everyone's number, or only the searched-for viewers'. Not a <table>: the outer one's styles would reach it. -->
          <div v-if="shown.length" class="viewers" role="table" :aria-label="name.value.value" v-on="on">
            <div class="vhead" role="row">
              <span role="columnheader">{{ t('counter.viewers.person') }}</span>
              <span role="columnheader" class="num">{{ t('counter.viewers.value') }}</span>
              <span role="columnheader"><span class="sr-only">{{ t('screenTools.media.actions') }}</span></span>
            </div>
            <div v-for="v in shown.slice(0, limit)" :key="v.twitch_user_id" class="vrow" role="row">
              <span class="who" role="cell">{{ t('counter.viewers.entry', { name: v.display_name, login: v.login }) }}</span>
              <span class="num" role="cell"><output class="value">{{ v.value }}</output></span>
              <span class="acts" role="cell">
                <Button :label="t('counter.plusOne')" icon="pi pi-plus" size="small" @click="step(v, 1)" />
                <Button
                  icon="pi pi-ellipsis-h"
                  text
                  size="small"
                  :aria-label="t('counter.more', { name: v.display_name })"
                  aria-haspopup="true"
                  @click="openMenu(v, $event)"
                />
              </span>
            </div>
          </div>
          <div v-if="shown.length > limit">
            <Button :label="t('shownList.more', { n: Math.min(STEP, shown.length - limit) })" text @click="limit += STEP" />
          </div>
          <Menu ref="menu" :model="menuItems" popup />
        </div>
      </td>
    </tr>
  </tbody>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Menu from 'openvue/menu'
import type { MenuItem } from 'openvue/menuitem'
import { computed, nextTick, onBeforeUnmount, ref, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from '../../../src/admin/api'
import { useDrawerSetting } from '../../../src/admin/drawer'
import limits from '../../../src/api/limits.json'
import { latestOnly } from '../../../src/admin/latest'
import { useSteadyRows } from '../../../src/admin/steadyRows'

type Count = Schemas['ViewerCountBody']
// What follows a request is a prop, not an emit: a search can unmount the row while the request is out, and Vue drops
// the emits of an unmounted component.
const props = defineProps<{
  counter: Schemas['ViewerCounterBody']
  onChanged: () => unknown
  onDeleted: (counter: Schemas['ViewerCounterBody']) => unknown
  onError: (error: unknown) => unknown
}>()
const { t } = useI18n()
const path = { params: { path: { id: props.counter.id } } }

// The list's name moves when an earlier mount of this row saved after it was gone.
const savedName = ref(props.counter.name)
watch(() => props.counter.name, (v) => (savedName.value = v))
const name = useDrawerSetting(savedName, async (v) => {
  await api(client.PUT('/api/admin/counters/viewers/{id}', { ...path, body: { name: v } }))
  props.onChanged()
})

const editing = ref(false)
const searching = ref(false)
const searchButton = ref<{ $el: HTMLElement }>()
const nameInput = useTemplateRef<{ $el: HTMLElement }>('nameInput')
const searchInput = useTemplateRef<{ $el: HTMLElement }>('searchInput')
const query = ref('')

async function toggleEdit() {
  editing.value = !editing.value
  if (editing.value) {
    await nextTick()
    nameInput.value?.$el.focus()
  }
}

async function toggleSearch() {
  searching.value = !searching.value
  if (searching.value) {
    await nextTick()
    searchInput.value?.$el.focus()
  } else {
    query.value = ''
    found.value = undefined
    await nextTick()
    searchButton.value?.$el.focus()
  }
}
/** What the last search found, and for what. */
const found = shallowRef<{ q: string; counts: Count[] }>()
let searchTimer: ReturnType<typeof setTimeout> | undefined
onBeforeUnmount(() => clearTimeout(searchTimer))
/** Searches once typing pauses, so each key press does not ask the Host. */
function searchSoon() {
  clearTimeout(searchTimer)
  searchTimer = setTimeout(() => void search(), 250)
}
async function search() {
  const q = query.value.trim()
  if (!q) {
    found.value = undefined
    return
  }
  try {
    const counts = await api(client.GET('/api/admin/counters/viewers/{id}/search', { params: { ...path.params, query: { q } } }))
    // A slower answer to an older query never replaces a newer one.
    if (q === query.value.trim()) found.value = { q, counts }
  } catch (e) {
    props.onError(e)
  }
}

// "See everyone": loaded when opened, `undefined` while closed. An answer that comes once it is closed stays out.
const all = shallowRef<Count[]>()
let open = false
const rows = computed(() => found.value?.counts ?? all.value)
// Highest first, so +1 can move a viewer: not while the list is in use, or the next press would count for another.
const { rows: shown, drop, on } = useSteadyRows(() => rows.value ?? [], (v) => v.twitch_user_id, { view: () => found.value?.q })
// A long count list opens fifty rows a press, as the other long lists do.
const STEP = 50
const limit = ref(STEP)
const loadAll = latestOnly(
  () => api(client.GET('/api/admin/counters/viewers/{id}/counts', path)),
  (counts) => open && (all.value = counts),
)
async function toggleAll() {
  open = !open
  if (!open) {
    all.value = undefined
    return
  }
  try {
    await loadAll()
  } catch (e) {
    open = false
    props.onError(e)
  }
}

/** Adds or takes one, then shows the new counts everywhere on the page. */
async function step(v: Count, delta: 1 | -1) {
  try {
    await api(client.POST('/api/admin/counters/viewers/{id}/add', { ...path, body: { twitch_user_id: v.twitch_user_id, delta } }))
    // Down to none, a viewer leaves the list.
    drop(v.twitch_user_id)
    await Promise.all([found.value && search(), all.value && loadAll()])
    props.onChanged()
  } catch (e) {
    props.onError(e)
  }
}

const menu = ref<InstanceType<typeof Menu>>()
const target = shallowRef<Count>()
function openMenu(v: Count, event: Event) {
  target.value = v
  menu.value?.toggle(event)
}
const menuItems = computed<MenuItem[]>(() => [
  { label: t('counter.minusOne'), icon: 'pi pi-minus', command: () => target.value && void step(target.value, -1) },
])

const confirming = ref(false)
const busy = ref(false)
const deleteButton = ref<{ $el: HTMLElement }>()
const cancelButton = ref<{ $el: HTMLElement }>()
async function ask() {
  confirming.value = true
  await nextTick()
  cancelButton.value?.$el.focus()
}
async function cancel() {
  confirming.value = false
  await nextTick()
  deleteButton.value?.$el.focus()
}
async function remove() {
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/counters/viewers/{id}', path))
    props.onDeleted(props.counter)
  } catch (e) {
    props.onError(e)
  } finally {
    busy.value = false
  }
}
</script>

<style scoped>
/* Narrow: the counter is one value among the others, under its column's name, as the old file. */
@container view (max-width: 45rem) {
  tbody.viewer-counter > tr > th[data-label][data-label] {
    grid-column: auto;
  }

  th[data-label]::before {
    content: attr(data-label);
    color: var(--p-text-muted-color);
    font-size: 0.75rem;
    font-weight: 400;
  }
}

.num {
  text-align: right;
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.end {
  text-align: right;
  white-space: nowrap;
}

.row-actions {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
}

/* Delete stands apart from the button before it, so a near miss does not land on it. */
.row-actions > :last-child {
  margin-inline-start: 12px;
}

.detail {
  display: flex;
  flex-direction: column;
  gap: 0.5rem;
  padding: 0.5rem 0;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 0.25rem;
  max-width: 20rem;
}

.muted,
.confirm p {
  margin: 0;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.value {
  font-weight: 700;
  font-variant-numeric: tabular-nums;
}

.viewers {
  max-width: 40rem;
}

.vhead,
.vrow {
  display: grid;
  grid-template-columns: minmax(0, 1fr) 3.5rem 8.5rem;
  align-items: center;
  gap: 0.5rem;
  padding: 0.25rem 0;
}

.vhead {
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
}

.vrow {
  border-top: 1px solid var(--p-surface-800);
}

.who {
  min-width: 0;
  overflow-wrap: anywhere;
}

.acts {
  display: flex;
  justify-content: flex-end;
  align-items: center;
  gap: 0.25rem;
}

.buttons {
  display: flex;
  gap: 0.5rem;
  margin-top: 0.5rem;
}
</style>
