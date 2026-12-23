<template>
  <!-- 虛擬形象 › 3D 形象: the VTuber Plus connection, its faces and its interactions. VSeeFace is not built yet (grey). -->
  <FullPage :status="status?.connected ? t('avatar.current', { face: t(`avatar.face.${status.expression}`) }) : undefined">
    <div class="avatar">
      <div class="apps">
        <section class="tbl-wrap" aria-labelledby="av-vtuberPlus">
          <div class="tbl-top">
            <h3 id="av-vtuberPlus" class="tbl-head">{{ t('avatar.apps.vtuberPlus') }}</h3>
            <RouterLink to="/settings/connections#vtuber-plus" class="p-button p-button-sm p-button-secondary">{{ t('avatar.setup') }}</RouterLink>
          </div>
          <!-- The address is copied when setting VTuber Plus up, so the line can be highlighted. -->
          <p class="empty-cell copyable">
            {{ status?.connected ? t('avatar.connected', { url: `ws://${status.address}/vtplus` }) : t('avatar.notConnected') }}
          </p>
          <dl class="health">
            <dt id="av-hp">{{ t('avatar.health') }}</dt>
            <dd class="hp-line">
              <span v-if="hp != null" class="meter" role="meter" aria-labelledby="av-hp" aria-valuemin="0" aria-valuemax="100" :aria-valuenow="hp">
                <i :style="{ transform: `scaleX(${hp / 100})` }"></i>
              </span>
              <span v-else class="meter" aria-hidden="true">
                <i :style="{ transform: `scaleX(${(hp ?? 0) / 100})` }"></i>
              </span>
              <b>{{ hp != null ? t('avatar.hpOf', { hp }) : EMPTY }}</b>
            </dd>
          </dl>
        </section>
        <section class="tbl-wrap" aria-labelledby="av-vseeface">
          <div class="tbl-top">
            <h3 id="av-vseeface" class="tbl-head">{{ t('avatar.apps.vseeface') }}</h3>
            <Button :label="t('avatar.setup')" severity="secondary" size="small" disabled />
          </div>
        </section>
      </div>

      <section class="tbl-wrap" aria-labelledby="av-faces">
        <h3 id="av-faces" class="tbl-head">{{ t('avatar.faces') }}</h3>
        <div class="faces">
          <Button
            v-for="f in FACES"
            :key="f"
            :label="t(`avatar.face.${f}`)"
            :severity="status?.expression === f ? undefined : 'secondary'"
            :aria-pressed="status?.expression === f"
            :disabled="!status?.connected"
            @click="express(f)"
          />
        </div>
      </section>

      <section class="tbl-wrap" aria-labelledby="av-interactions">
        <ShownList ref="found" skip :items="interactions" head-class="tbl-top" :label="t('shownList.search.avatar')" :text="(i) => i.name">
        <template #head>
          <h3 id="av-interactions" class="tbl-head">{{ t('avatar.interactions') }}</h3>
        </template>
        <template #action>
          <Button ref="addButton" :label="t('avatar.add')" icon="pi pi-plus" @click="found?.reveal(), dialog?.open()" />
        </template>
        <template #default="{ items }">
        <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="load" />
        <p v-if="!loaded && !loadFailed">{{ t('app.loading') }}</p>
        <div v-else-if="loaded && !interactions.length" class="empty"><i class="pi pi-face-smile" aria-hidden="true"></i><b>{{ t('avatar.noInteractions') }}</b></div>
        <table v-else-if="loaded" class="table interactions">
          <thead>
            <tr>
              <th scope="col">{{ t('avatar.name') }}</th>
              <th scope="col">{{ t('avatar.content') }}</th>
              <th scope="col">{{ t('avatar.triggers') }}</th>
              <th scope="col"><span class="sr-only">{{ t('avatar.test') }}</span></th>
              <th scope="col"><span class="sr-only">{{ t('avatar.editTitle') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr v-for="i in items" :key="i.id" :data-interaction="i.id">
              <th scope="row">{{ i.name }}</th>
              <td :data-label="t('avatar.content')" class="note">{{ i.steps.map(stepText).join(' → ') }}</td>
              <td :data-label="t('avatar.triggers')">{{ formatList(i.triggers.map(triggerText)) || EMPTY }}</td>
              <td class="end">
                <Button
                  v-if="status?.running === i.id"
                  :label="t('avatar.stop')"
                  icon="pi pi-stop-circle"
                  severity="secondary"
                  size="small"
                  :aria-label="t('avatar.stopLabel', { name: i.name })"
                  @click="stop(i)"
                />
                <Button v-else :label="t('avatar.test')" icon="pi pi-play" severity="secondary" size="small" @click="test(i)" />
              </td>
              <td class="end">
                <Button icon="pi pi-pencil" text :aria-label="t('avatar.editLabel', { name: i.name })" @click="dialog?.open(i)" />
              </td>
            </tr>
          </tbody>
        </table>
        </template>
        </ShownList>
        <div class="tbl-foot">
          <span class="note">{{ t('avatar.twice') }}</span>
        </div>
      </section>
    </div>
    <AvatarInteractionDialog ref="dialog" :running="status?.running" @changed="load" @added="showAdded" @removed="afterRemoved" />
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import LoadFailed from './LoadFailed.vue'
import ShownList from './ShownList.vue'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import AvatarInteractionDialog from './AvatarInteractionDialog.vue'
import { CUSTOM, FACES, type Step, type Trigger, isItems, isTimed, runSeconds, toForm } from './avatarSteps'
import FullPage from './FullPage.vue'
import { useLiveEvents } from './liveState'
import { keepFocus, nextRow } from './page'
import { revealFocus } from './revealFocus'
import { errorToast, infoToast, successToast } from './toasts'
import { EMPTY } from './units'
import { formatList } from '../format'
import { latestOnly } from './latest'

type Interaction = Schemas['InteractionBody']

const { t } = useI18n()
const found = useTemplateRef<{ reveal: (match?: (i: Interaction) => boolean) => void }>('found')
const live = useLiveEvents()
const status = computed(() => live.value.avatar)
const hp = computed(() => live.value.hp)
const toast = useToast()
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
// The page follows the face from `avatar.status`; a refusal (VTuber Plus just closed) shows as a toast.
async function express(expression: Schemas['Expression']) {
  try {
    await api(client.PUT('/api/admin/vtuber-plus/expression', { body: { expression } }))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

const interactions = ref<Interaction[]>([])
const loadFailed = ref('')
const loaded = ref(false)
const dialog = ref<InstanceType<typeof AvatarInteractionDialog>>()
const addButton = ref<{ $el: HTMLElement }>()
const load = latestOnly(
  () => api(client.GET('/api/admin/avatar/interactions')),
  (list) => {
    interactions.value = list
    loaded.value = true
    loadFailed.value = ''
  },
  (e) => (loadFailed.value = message(e)),
)
async function showAdded(id: string) {
  await load()
  found.value?.reveal((i) => i.id === id)
  await nextTick()
  void revealFocus(() => document.querySelector<HTMLElement>(`[data-interaction="${id}"] td:last-child button`))
}
// The row whose edit button opened the dialog goes: the next one's gets the focus.
async function afterRemoved(id: string) {
  const next = nextRow('[data-interaction]', document.querySelector(`[data-interaction="${id}"]`))
  await load()
  await keepFocus(() => next()?.querySelector<HTMLElement>('td:last-child button') ?? addButton.value?.$el)
}
void load()

/** A step as the prototype lists it, e.g. 「掉落 鐵砧 · 傷害 30」. */
const triggerText = (x: Trigger) => (x.kind === 'reward' ? t('avatar.onReward', { title: x.title }) : t(`avatar.on.${x.kind}`))

function stepText(s: Step) {
  const f = toForm(s)
  const act = t(`avatar.act.${f.act}`)
  if (isItems(f.act)) {
    const item = f.what === CUSTOM ? t('avatar.item.number', { n: f.idx }) : t(`avatar.item.${f.what}`)
    const parts = [`${act} ${item}`]
    if (f.mode === 'for_seconds') parts.push(t('avatar.summary.forSeconds', { n: f.n, rate: f.perSecond }))
    else if (f.n > 1) parts.push(t('avatar.summary.count', { n: f.n }))
    if (f.damage) parts.push(t('avatar.summary.damage', { n: f.damage }))
    return parts.join(' · ')
  }
  if (isTimed(f.act)) return `${act} · ${t('avatar.summary.reset', { n: f.n })}`
  if (f.act === 'expression') return `${act} ${t(`avatar.face.${f.what}`)}`
  if (f.act === 'camera') return `${act} ${t('avatar.cameraN', { n: f.what })}`
  if (f.act === 'fx') return `${act} ${t(`avatar.fx.${f.what}`)}`
  return act
}

async function test(i: Interaction) {
  try {
    await api(client.POST('/api/admin/avatar/interactions/test', { body: { steps: i.steps, id: i.id } }))
    const n = runSeconds(i.steps)
    toast.add(successToast(n ? t('avatar.sentFor', { name: i.name, n }) : t('avatar.sent', { name: i.name })))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}

async function stop(i: Interaction) {
  try {
    await api(client.POST('/api/admin/avatar/interactions/stop', { body: { key: i.id } }))
    toast.add(infoToast(t('avatar.stopped', { name: i.name })))
  } catch (e) {
    toast.add(errorToast(message(e)))
  }
}
</script>

<style scoped>
.end {
  text-align: end;
}

/* 測試 keeps its word on a phone (the shared narrow table leaves only icons). */
.table.table.interactions td .p-button :deep(.p-button-label) {
  position: static;
  width: auto;
  height: auto;
  clip-path: none;
}

/* A narrow page: name and edit, what it does, then what triggers it and the test button. */
@container view (max-width: 45rem) {
  .table.table.interactions tbody tr {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    gap: 0.25rem 0.75rem;
  }

  .table.table.interactions tbody td::before {
    content: none;
  }

  .table.table.interactions tbody th {
    grid-area: 1 / 1;
  }

  .table.table.interactions tbody td:last-child {
    grid-area: 1 / 2;
  }

  .table.table.interactions tbody td:nth-child(2) {
    grid-area: 2 / 1 / 3 / 3;
  }

  .table.table.interactions tbody td:nth-child(3) {
    grid-area: 3 / 1;
  }

  .table.table.interactions tbody td:nth-child(4) {
    grid-area: 3 / 2;
  }
}

/* A name or a trigger breaks between the items, not inside a word, unless one alone is wider than the card. */
.table.interactions :is(th, td) {
  overflow-wrap: anywhere;
  word-break: keep-all;
}

.health {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr);
  gap: 0.625rem 1rem;
  align-items: center;
  margin: 0;
  padding: 0 0.75rem 0.75rem;
}

.health dd {
  margin: 0;
}

.hp-line {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.meter {
  flex: 1;
  max-width: 20rem;
  height: 0.75rem;
  overflow: hidden;
  border-radius: 999px;
  background: var(--p-content-border-color);
}

.meter i {
  display: block;
  height: 100%;
  background: var(--p-green-500);
  transform-origin: left;
  transition: transform 0.12s;
}

.hp-line b {
  font-variant-numeric: tabular-nums;
}

.avatar {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
  max-width: 90rem;
}

.avatar .tbl-wrap {
  margin-top: 0;
}

.apps {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(22rem, 100%), 1fr));
  gap: 1rem;
}

.faces {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
  padding: 0.75rem;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}
</style>
