<template>
  <!-- 設定 › 設定檔: one set of settings per kind of stream, compared side by side. Drawn ahead of its backend. -->
  <div class="tbl-wrap card">
    <div class="tbl-top">
      <h3 class="tbl-head" aria-hidden="true">{{ t('profiles.heading') }}</h3>
      <Button ref="addButton" :label="t('profiles.add')" icon="pi pi-plus" @click="openAdd" />
    </div>
    <ProfileDone @closed="focusActive" />
    <div class="scroll">
      <table class="pf-table">
        <thead>
          <tr>
            <th><span class="sr-only">{{ t('profiles.item') }}</span></th>
            <th v-for="p in profiles.list" :key="p.name" scope="col" :class="{ on: p.name === profiles.active }">
              <div class="col">
                <span>
                  <b>{{ p.name }}</b>
                  <Button icon="pi pi-ellipsis-h" text rounded size="small" data-more aria-haspopup="menu" :aria-label="t('profiles.more', { name: p.name })" @click="openMenu($event, p)" />
                </span>
                <span v-if="p.name === profiles.active" class="tag-pill in-use">{{ t('profiles.inUse') }}</span>
                <Button v-else :label="t('profiles.switch')" severity="secondary" size="small" :aria-label="t('profiles.switchTo', { name: p.name })" @click="use(p)" />
              </div>
            </th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="[label, key] in rows" :key="key">
            <th scope="row">{{ label }}</th>
            <td v-for="p in profiles.list" :key="p.name" :class="{ on: p.name === profiles.active }">{{ p[key] }}</td>
          </tr>
        </tbody>
      </table>
    </div>
    <p class="help"><span v-if="differing.length">{{ t('profiles.onlyDiffering') }}</span>{{ t('profiles.shared') }}</p>
  </div>
  <Menu ref="menu" :model="menuItems" popup />

  <AppDialog ref="nameDialog" class="sheet pf-dialog" aria-labelledby="pf-title">
    <form @submit.prevent="saveName">
      <h2 id="pf-title">{{ t(target ? 'profiles.renameTitle' : 'profiles.add') }}</h2>
      <div class="field">
        <label for="pf-name">{{ t('profiles.name') }}</label>
        <InputText id="pf-name" v-model="name" :maxlength="limits.profiles.nameMax" autocomplete="off" aria-describedby="pf-error" @input="typed = true" @keydown.enter="onEnter" />
        <span id="pf-error" class="error" role="alert">{{ shownError }}</span>
      </div>
      <div v-if="!target" class="starts" role="radiogroup" :aria-label="t('profiles.startFrom')">
        <label><input type="radio" name="pf-start" checked />{{ t('profiles.copyCurrent', { name: profiles.active }) }}</label>
        <label class="disabled"><input type="radio" name="pf-start" disabled />{{ t('profiles.templateStructure') }}</label>
        <label class="disabled"><input type="radio" name="pf-start" disabled />{{ t('profiles.templateSafe') }}</label>
      </div>
      <div class="buttons sheet-actions">
        <Button :label="t('profiles.cancel')" severity="secondary" text @click="nameDialog?.close()" />
        <Button type="submit" :label="t(target ? 'profiles.save' : 'profiles.create')" :disabled="!!error" />
      </div>
    </form>
  </AppDialog>

  <AppDialog ref="deleteDialog" class="sheet pf-dialog" aria-labelledby="pf-delete-title">
    <h2 id="pf-delete-title">{{ t('profiles.deleteTitle', { name: target?.name }) }}</h2>
    <p>{{ t('profiles.deleteText') }}</p>
    <div class="buttons sheet-actions">
      <Button :label="t('profiles.cancel')" severity="secondary" text @click="deleteDialog?.close()" />
      <Button :label="t('profiles.delete')" severity="danger" @click="remove" />
    </div>
  </AppDialog>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Menu from 'openvue/menu'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref } from 'vue'
import { useI18n } from 'vue-i18n'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { errorMessage } from '../../../src/i18n'
import { successToast } from '../../../src/admin/toasts'
import limits from '../../../src/api/limits.json'
import ProfileDone from '../shell/ProfileDone.vue'
import { PROFILE_ROWS, type Profile, profiles, useProfile } from '../shell/profiles'

defineProps<{ shown?: boolean; loadText?: string }>()
const { t } = useI18n()
const toast = useToast()
const menu = ref<InstanceType<typeof Menu>>()
const nameDialog = ref<InstanceType<typeof AppDialog>>()
const deleteDialog = ref<InstanceType<typeof AppDialog>>()
const addButton = ref<{ $el: HTMLElement }>()
/** The profile being renamed or deleted; none while adding one. */
const target = ref<Profile>()
const name = ref('')
const typed = ref(false)

// Only what differs between them, unless nothing does.
const differing = computed(() => PROFILE_ROWS.filter(([, key]) => new Set(profiles.list.map((p) => p[key])).size > 1))
const rows = computed(() => (differing.value.length ? differing.value : PROFILE_ROWS))

const error = computed(() => {
  const value = name.value.trim()
  if (!value) return t('profiles.needName')
  // The name is a segment of the profile's URL, where these two are read as folders.
  if (value === '.' || value === '..') return errorMessage('profiles.invalid_name')
  return profiles.list.some((p) => p !== target.value && p.name === value) ? t('profiles.sameName') : ''
})
// An empty new name is not an error yet.
const shownError = computed(() => (typed.value && (target.value || name.value.trim()) ? error.value : ''))

const moreButtons = () => document.querySelectorAll<HTMLElement>('[data-more]')
const focusActive = async () => {
  await nextTick()
  moreButtons()[profiles.list.findIndex((p) => p.name === profiles.active)]?.focus()
}

async function use(p: Profile) {
  const at = profiles.list.indexOf(p)
  useProfile(p.name)
  await nextTick()
  moreButtons()[at]?.focus()
}

const menuItems = computed(() => [
  { label: t('profiles.rename'), icon: 'pi pi-pen-to-square', command: openRename },
  {
    label: t('profiles.delete'),
    icon: 'pi pi-trash',
    disabled: target.value?.name === profiles.active || profiles.list.length === 1,
    command: () => deleteDialog.value?.open(),
  },
])
let opener: HTMLElement | undefined
function openMenu(event: Event, p: Profile) {
  target.value = p
  opener = event.currentTarget as HTMLElement
  menu.value?.toggle(event)
}

function openAdd() {
  target.value = undefined
  name.value = ''
  typed.value = false
  nameDialog.value?.open()
}
function openRename() {
  // The dialog gives focus back to the ⋯ button, not to the closed menu.
  opener?.focus()
  name.value = target.value!.name
  typed.value = false
  nameDialog.value?.open()
}
// An IME confirms a word with Enter; that one must not submit.
function onEnter(e: KeyboardEvent) {
  if (e.isComposing) e.preventDefault()
}
function saveName() {
  typed.value = true
  if (error.value) return
  const value = name.value.trim()
  const renamed = target.value
  if (renamed) {
    if (profiles.active === renamed.name) profiles.active = value
    renamed.name = value
    profiles.done = ''
  } else {
    profiles.list.push({ ...profiles.list.find((p) => p.name === profiles.active)!, name: value })
    toast.add(successToast(t('profiles.created')))
  }
  nameDialog.value?.close()
}

async function remove() {
  profiles.list.splice(profiles.list.indexOf(target.value!), 1)
  profiles.previous = profiles.done = ''
  deleteDialog.value?.close()
  toast.add(successToast(t('profiles.deleted')))
  await nextTick()
  addButton.value?.$el.focus()
}
</script>

<style scoped>
.card {
  margin-top: 0;
  max-width: 52rem;
}

.scroll {
  overflow-x: auto;
  padding: 0 1rem;
}

.pf-table {
  width: 100%;
  border-collapse: collapse;
}

.pf-table th,
.pf-table td {
  padding: 0.5rem 0.625rem;
  border-bottom: 1px solid var(--p-content-border-color);
  text-align: center;
  white-space: nowrap;
}

.pf-table thead th {
  vertical-align: top;
}

.pf-table th:first-child {
  min-width: 4em;
  white-space: normal;
  color: var(--p-text-muted-color);
  font-weight: 400;
  text-align: left;
}

.pf-table .on {
  background: var(--p-surface-800);
}

.col {
  display: grid;
  justify-items: center;
  gap: 0.25rem;
}

.col > span:first-child {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
}

.col b {
  width: max-content;
  max-width: 6em;
  overflow-wrap: anywhere;
  white-space: normal;
}

.in-use {
  background: color-mix(in srgb, var(--p-green-500) 18%, transparent);
  color: var(--p-green-500);
}

@media (max-width: 600px) {
  .scroll {
    padding: 0 0.5rem;
  }

  .pf-table {
    font-size: 0.8125rem;
  }

  .pf-table th,
  .pf-table td {
    padding-inline: 0.1875rem;
  }

  /* The menu button goes under a profile's name, so three columns fit a phone. */
  .col > span:first-child {
    flex-wrap: wrap;
    justify-content: center;
    gap: 0;
  }

  .col b {
    max-width: 4.5em;
  }

  .col b {
    max-width: 4em;
  }
}

.help {
  margin: 0;
  padding: 0.75rem 1.25rem 1.25rem;
}

.pf-dialog {
  width: min(30rem, calc(100vw - 2rem));
}

.field {
  display: grid;
  gap: 0.25rem;
  margin-bottom: 0.75rem;
}

.error {
  color: var(--p-red-400);
}

.starts {
  display: grid;
  gap: 0.5rem;
  margin-bottom: 0.75rem;
}

.starts label {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  padding: 0.5rem 0.75rem;
  border: 1px solid var(--p-content-border-color);
  border-radius: 6px;
}

.starts .disabled {
  color: var(--p-text-muted-color);
}

.buttons {
  display: flex;
  flex-wrap: wrap;
  justify-content: flex-end;
  gap: 0.5rem;
}
</style>
