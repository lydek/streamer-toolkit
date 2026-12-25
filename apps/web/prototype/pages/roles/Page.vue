<template>
  <!-- 自訂身分組: the streamer's own viewer groups. Drawn ahead of its backend. -->
  <FullPage>
    <div class="tbl-wrap">
      <ShownList ref="found" skip :items="groups" head-class="tbl-top" :label="t('shownList.search.roles')" :text="(g) => g.name">
      <template #head>
        <h3 class="tbl-head">{{ t('viewers.groups.name') }}</h3>
      </template>
      <template #action>
        <Button ref="addButton" :label="t('viewers.groups.add')" icon="pi pi-plus" @click="found?.reveal(), add()" />
      </template>
      <template #default="{ items }">
      <table class="fixed-cols act-beside table">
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
          <tr v-for="g in items" :key="g.name" v-memo="[g.name, g.color, g.count, g.show]">
            <td :data-label="t('viewers.groups.name')"><b>{{ g.name }}</b></td>
            <td :data-label="t('viewers.groups.color')" class="to-end"><RoleChip :name="g.name" :color="g.color" /></td>
            <td :data-label="t('viewers.groups.count')" class="num">{{ g.count }}</td>
            <td :data-label="t('viewers.groups.inChat')"><ToggleSwitch v-model="g.show" :aria-label="t('viewers.groups.show', { name: g.name })" /></td>
            <td class="end"><Button icon="pi pi-pencil" text :data-edit="g.name" :aria-label="t('viewers.groups.editLabel', { name: g.name })" @click="open(g)" /></td>
          </tr>
          <tr v-if="!groups.length">
            <td colspan="5" class="muted">{{ t('viewers.groups.empty') }}</td>
          </tr>
        </tbody>
      </table>
      <div class="tbl-foot">
        <span class="muted">{{ t('viewers.groups.note') }}</span>
      </div>
      </template>
      </ShownList>
    </div>
    <AppDialog ref="dialog" class="sheet group-dialog" aria-labelledby="gr-title" @close="reveal">
      <form @submit.prevent="save">
        <h2 id="gr-title">{{ t(editing ? 'viewers.groups.editTitle' : 'viewers.groups.add') }}</h2>
        <div class="field">
          <label for="gr-name">{{ t('viewers.groups.field') }}</label>
          <InputText id="gr-name" v-model="name" v-filled :maxlength="limits.roles.groupNameMax" :invalid="!!error" @input="error = ''" @keydown.enter="onEnter" />
        </div>
        <div class="field">
          <label for="gr-color">{{ t('viewers.groups.color') }}</label>
          <input id="gr-color" v-model="color" type="color" />
        </div>
        <p v-if="error" class="error" role="alert">{{ error }}</p>
        <div class="buttons sheet-actions">
          <Button v-if="editing" :label="t('viewers.groups.delete')" icon="pi pi-trash" severity="danger" text class="delete" @click="askRemove" />
          <Button :label="t('viewers.groups.cancel')" severity="secondary" text @click="dialog?.close()" />
          <Button type="submit" :label="t('viewers.groups.save')" />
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
import { nextTick, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from '../../../src/admin/ShownList.vue'
import AppDialog from '../../../src/admin/AppDialog.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { revealFocus } from '../../../src/admin/revealFocus'
import { errorToast, successToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'
import { vFilled } from '../../../src/admin/validity'
import ConfirmDialog from '../../../src/admin/ConfirmDialog.vue'
import RoleChip from '../viewers/RoleChip.vue'
import { type Group, groups, removeGroup } from '../viewers/store'

const MAX_GROUPS = 20

const { t } = useI18n()
const found = useTemplateRef<{ reveal: (match?: (g: Group) => boolean) => void }>('found')
const toast = useToast()
const dialog = ref<InstanceType<typeof AppDialog>>()
const confirm = ref<InstanceType<typeof ConfirmDialog>>()
const addButton = ref<{ $el: HTMLElement }>()
const editing = ref<Group>()
const name = ref('')
const color = ref('')
const error = ref('')
// A group was just added: its row is last, and is shown once the dialog has closed.
let added = false
function reveal() {
  if (added) {
    found.value?.reveal((g) => g === groups[groups.length - 1])
    void revealFocus(() => document.querySelector<HTMLElement>('.table tbody tr:last-child [data-edit]'))
  }
  added = false
}

function open(group?: Group) {
  editing.value = group
  name.value = group?.name ?? ''
  color.value = group?.color ?? '#a78bfa'
  error.value = ''
  dialog.value?.open()
}
function add() {
  if (groups.length >= MAX_GROUPS) toast.add(errorToast(t('viewers.groups.full')))
  else open()
}
// An IME confirms a word with Enter; that one must not submit.
function onEnter(e: KeyboardEvent) {
  if (e.isComposing) e.preventDefault()
}

const taken = () => [
  ...['all', 'broadcaster', 'moderator', 'vip', 'subscriber', 'test'].map((r) => t(`viewers.roles.${r}`)),
  ...groups.filter((g) => g !== editing.value).map((g) => g.name),
]
async function save() {
  const value = name.value.trim()
  if (!value) return
  error.value = taken().some((x) => x.toLowerCase() === value.toLowerCase()) ? t('viewers.groups.sameName') : ''
  if (error.value) return
  const edited = editing.value
  if (edited) Object.assign(edited, { name: value, color: color.value })
  else groups.push({ name: value, color: color.value, count: 0, show: true })
  added = !edited
  dialog.value?.close()
  toast.add(successToast(t('viewers.groups.saved', { name: value })))
  await nextTick()
  // By name: with only part of the list drawn, a row's place among the buttons is not its place in the list.
  if (edited) [...document.querySelectorAll<HTMLElement>('[data-edit]')].find((el) => el.dataset.edit === value)?.focus()
}

function askRemove() {
  const group = editing.value!
  confirm.value?.ask({
    title: t('viewers.groups.deleteTitle', { name: group.name }),
    text: t('viewers.groups.deleteText', { n: group.count }),
    ok: t('viewers.groups.delete'),
    then: async () => {
      removeGroup(group)
      dialog.value?.close()
      toast.add(successToast(t('viewers.groups.deleted', { name: group.name })))
      await nextTick()
      addButton.value?.$el.focus()
    },
  })
}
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
