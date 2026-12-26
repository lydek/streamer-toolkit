<template>
  <!-- 自訂身分組: the streamer's own viewer groups, in the order they were made. All local data. -->
  <FullPage without-twitch>
    <div class="tbl-wrap">
      <ShownList ref="found" skip :items="list ?? []" head-class="tbl-top" :label="t('shownList.search.roles')" :text="(g) => g.name">
      <template #head>
        <h3 class="tbl-head">{{ t('viewers.groups.name') }}</h3>
      </template>
      <template #action>
        <Button ref="addButton" :label="t('viewers.groups.add')" icon="pi pi-plus" @click="found?.reveal(), open()" />
      </template>
      <template #default="{ items }">
      <LoadFailed v-if="failed" :message="failed" @retry="load" />
      <template v-else-if="list">
        <table v-if="list.length" class="fixed-cols act-beside table">
          <thead>
            <tr>
              <th scope="col">{{ t('viewers.groups.name') }}</th>
              <th scope="col">{{ t('viewers.groups.color') }}</th>
              <th scope="col" class="num">{{ t('viewers.groups.count') }}</th>
              <th scope="col">{{ t('viewers.groups.inChat') }}</th>
              <th scope="col"><span class="sr-only">{{ t('viewers.groups.edit') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="g in items" :key="g.id" v-memo="[g.name, g.color, g.members, switches.of(g.id, g.show_in_chat)]">
              <td :data-label="t('viewers.groups.name')"><b>{{ g.name }}</b></td>
              <td :data-label="t('viewers.groups.color')" class="to-end"><RoleChip :name="g.name" :color="g.color" /></td>
              <td :data-label="t('viewers.groups.count')" class="num">{{ g.members }}</td>
              <td :data-label="t('viewers.groups.inChat')">
                <ToggleSwitch :model-value="switches.of(g.id, g.show_in_chat)" :aria-label="t('viewers.groups.show', { name: g.name })" @update:model-value="(on: boolean) => show(g, on)" />
              </td>
              <td class="end"><Button icon="pi pi-pencil" text :data-edit="g.id" :aria-label="t('viewers.groups.editLabel', { name: g.name })" @click="open(g)" /></td>
            </tr>
          </tbody>
        </table>
        <div v-else class="empty"><i class="pi pi-tags" aria-hidden="true"></i><b>{{ t('viewers.groups.empty') }}</b></div>
      </template>
      </template>
      </ShownList>
      <div class="tbl-foot">
        <span class="muted">{{ t('viewers.groups.note') }}</span>
      </div>
    </div>
    <AppDialog ref="dialog" class="sheet group-dialog" aria-labelledby="gr-title" @close="reveal">
      <form @submit.prevent="save">
        <h2 id="gr-title">{{ t(editing ? 'viewers.groups.editTitle' : 'viewers.groups.add') }}</h2>
        <div class="field">
          <label for="gr-name">{{ t('viewers.groups.field') }}</label>
          <InputText id="gr-name" v-model="name" v-filled :maxlength="limits.roles.groupNameMax" autocomplete="off" :invalid="!!error" @input="error = ''" @keydown.enter="onEnter" />
        </div>
        <div class="field">
          <label for="gr-color">{{ t('viewers.groups.color') }}</label>
          <input id="gr-color" v-model="color" type="color" />
        </div>
        <p v-if="error" class="error" role="alert">{{ error }}</p>
        <div class="buttons sheet-actions">
          <Button v-if="editing" :label="t('viewers.groups.delete')" icon="pi pi-trash" severity="danger" text class="delete" :disabled="busy" @click="askRemove" />
          <Button :label="t('viewers.groups.cancel')" severity="secondary" text @click="dialog?.close()" />
          <Button type="submit" :label="t('viewers.groups.save')" :disabled="busy" />
        </div>
      </form>
      <!-- Inside the dialog, so it opens over it. -->
      <ConfirmDialog ref="confirm" danger />
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { nextTick, ref, shallowRef, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import LoadFailed from './LoadFailed.vue'
import ShownList from './ShownList.vue'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { ApiError, type Schemas, api, client } from './api'
import ConfirmDialog from './ConfirmDialog.vue'
import FullPage from './FullPage.vue'
import RoleChip from './RoleChip.vue'
import { keepFocus, keepFocusWhile } from './page'
import { revealFocus } from './revealFocus'
import { useSwitchValues } from './switchValues'
import { errorToast, successToast } from './toasts'
import limits from '../api/limits.json'
import { latestOnly } from './latest'
import { vFilled } from './validity'

type Group = Schemas['ViewerGroup']

const { t } = useI18n()
const found = useTemplateRef<{ reveal: (match?: (g: Group) => boolean) => void }>('found')
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const confirm = ref<InstanceType<typeof ConfirmDialog>>()
const addButton = ref<{ $el: HTMLElement }>()
const list = shallowRef<Group[]>()
const failed = ref('')
const editing = ref<Group>()
const name = ref('')
const color = ref('')
const error = ref('')
const busy = ref(false)
keepFocusWhile(() => busy.value)
// The group just added, shown once the dialog has closed.
let added = ''
function reveal() {
  const id = added
  added = ''
  if (!id) return
  found.value?.reveal((g) => g.id === id)
  void revealFocus(() => document.querySelector<HTMLElement>(`[data-edit="${id}"]`))
}

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))

const load = latestOnly(
  () => api(client.GET('/api/admin/viewers/groups')),
  (groups) => {
    list.value = groups
    failed.value = ''
  },
  (e) => (failed.value = message(e)),
)

const path = (g: Group) => ({ params: { path: { group_id: g.id } } })

const switches = useSwitchValues()
const show = (g: Group, on: boolean) =>
  switches.click(g.id, on, async () => {
    // Its name or colour is being saved: the switch goes back rather than send the old ones.
    if (busy.value) return
    try {
      await api(client.PUT('/api/admin/viewers/groups/{group_id}', { ...path(g), body: { name: g.name, color: g.color, show_in_chat: on } }))
    } catch (e) {
      toast.add(errorToast(message(e)))
    }
    // Either way the switch shows what is stored.
    await load()
  })

function open(group?: Group) {
  editing.value = group
  name.value = group?.name ?? ''
  color.value = group?.color ?? '#a78bfa'
  error.value = ''
  dialog.value?.open()
}
// An IME confirms a word with Enter; that one must not submit.
function onEnter(e: KeyboardEvent) {
  if (e.isComposing) e.preventDefault()
}

async function save() {
  if (busy.value) return
  busy.value = true
  const edited = editing.value
  const body = { name: name.value.trim(), color: color.value }
  // The switch may have been changed since the dialog opened, or be saving now.
  const stored = list.value?.find((g) => g.id === edited?.id) ?? edited
  // The dialog can be closed and opened on another group meanwhile.
  const same = dialog.value!.session()
  try {
    if (edited) await api(client.PUT('/api/admin/viewers/groups/{group_id}', { ...path(edited), body: { ...body, show_in_chat: switches.of(edited.id, stored!.show_in_chat) } }))
    else {
      const created = await api(client.POST('/api/admin/viewers/groups', { body }))
      // Before the dialog closes, so the row is there to take the focus.
      await load()
      added = created?.id ?? ''
    }
  } catch (e) {
    // The Host's rules are the only ones: what it refuses is said in the dialog.
    if (same()) error.value = message(e)
    else toast.add(errorToast(message(e)))
    return
  } finally {
    busy.value = false
  }
  const shown = same()
  if (shown) dialog.value?.close()
  else reveal()
  toast.add(successToast(t('viewers.groups.saved', { name: body.name })))
  if (edited) await load()
  await nextTick()
  // The row was drawn again: the focus goes back to it by ID.
  if (edited && shown) document.querySelector<HTMLElement>(`[data-edit="${edited.id}"]`)?.focus()
}

function askRemove() {
  const group = editing.value!
  confirm.value?.ask({
    title: t('viewers.groups.deleteTitle', { name: group.name }),
    text: t('viewers.groups.deleteText', { n: group.members }),
    ok: t('viewers.groups.delete'),
    then: () => void remove(group),
  })
}

async function remove(group: Group) {
  if (busy.value) return
  busy.value = true
  const same = dialog.value!.session()
  try {
    await api(client.DELETE('/api/admin/viewers/groups/{group_id}', path(group)))
    if (same()) dialog.value?.close()
    toast.add(successToast(t('viewers.groups.deleted', { name: group.name })))
    await load()
    // The row the dialog was opened from is gone.
    await keepFocus(() => addButton.value?.$el)
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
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

.group-dialog {
  width: min(24rem, calc(100vw - 2rem));
}

.field {
  display: grid;
  gap: 0.25rem;
  margin-bottom: 0.75rem;
}

.field input[type='color'] {
  width: 4rem;
  height: 2.5rem;
  padding: 0.125rem;
  border: 1px solid var(--p-surface-600);
  border-radius: 6px;
  background: none;
}

.error {
  color: var(--p-red-400);
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
}

.delete {
  margin-inline-end: auto;
}

.fixed-cols thead th:nth-child(3) {
  width: 6rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 7rem;
}

.fixed-cols thead th:nth-child(5) {
  width: 4rem;
}
</style>
