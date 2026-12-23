<template>
  <!-- 虛擬形象 › 3D 形象: the VTuber Plus connection, its faces and its interactions. VSeeFace is not built yet (grey). -->
  <FullPage :status="status?.connected ? t('avatar.current', { face: t(`avatar.face.${status.expression}`) }) : undefined">
    <div class="avatar">
      <div class="apps">
        <section class="tbl-wrap" aria-labelledby="av-vtuberPlus">
          <div class="tbl-top">
            <div class="app-head">
              <span class="badge tint-green" aria-hidden="true"><i class="pi pi-box"></i></span>
              <div>
                <h3 id="av-vtuberPlus" class="tbl-head">{{ t('avatar.apps.vtuberPlus') }}</h3>
                <span class="sub copyable">
                  <span class="dot" :class="{ on: status?.connected }" aria-hidden="true"></span>
                  {{ status?.connected ? t('avatar.connected', { url: `ws://${status.address}/vtplus` }) : t('avatar.notConnected') }}
                </span>
              </div>
            </div>
            <RouterLink to="/settings/connections#vtuber-plus" class="p-button p-button-sm p-button-secondary">{{ t('avatar.setup') }}</RouterLink>
          </div>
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
        <section class="tbl-wrap soon" aria-labelledby="av-vseeface">
          <div class="tbl-top">
            <div class="app-head">
              <span class="badge tint-blue" aria-hidden="true"><i class="pi pi-video"></i></span>
              <h3 id="av-vseeface" class="tbl-head">{{ t('avatar.apps.vseeface') }}</h3>
            </div>
            <Button :label="t('avatar.setup')" severity="secondary" size="small" disabled />
          </div>
        </section>
      </div>

      <section aria-labelledby="av-faces">
        <h3 id="av-faces" class="tbl-head">{{ t('avatar.faces') }}</h3>
        <div class="faces">
          <button v-for="f in FACES" :key="f" type="button" :title="FACE_NAMES[f]" :aria-pressed="status?.expression === f" :disabled="!status?.connected" @click="express(f)">
            <i :class="FACE_ICONS[f]" aria-hidden="true"></i>{{ t(`avatar.face.${f}`) }}
          </button>
        </div>
      </section>

      <section aria-labelledby="av-interactions">
        <ShownList ref="found" skip :items="interactions" head-class="sec-top" :label="t('shownList.search.avatar')" :text="(i) => i.name">
        <template #head>
          <h3 id="av-interactions" class="tbl-head">{{ t('avatar.interactions') }}</h3>
        </template>
        <template #action>
          <Button ref="addButton" :label="t('avatar.add')" icon="pi pi-plus" @click="found?.reveal(), dialog?.open()" />
        </template>
        <template #default="{ items }">
        <div class="tbl-wrap">
          <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="load" />
          <p v-if="!loaded && !loadFailed">{{ t('app.loading') }}</p>
          <div v-else-if="loaded && !interactions.length" class="empty"><i class="pi pi-face-smile" aria-hidden="true"></i><b>{{ t('avatar.noInteractions') }}</b></div>
          <table v-else-if="loaded" class="fixed-cols table interactions">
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
          <div class="tbl-foot">
            <span class="note">{{ t('avatar.twice') }}</span>
          </div>
        </div>
        </template>
        </ShownList>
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
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import ShownList from '../../../src/admin/ShownList.vue'
import { errorMessage } from '../../../src/i18n'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import AvatarInteractionDialog from '../../../src/admin/AvatarInteractionDialog.vue'
import { CUSTOM, FACES, type Step, type Trigger, isItems, isTimed, runSeconds, toForm } from '../../../src/admin/avatarSteps'
import FullPage from '../../../src/admin/FullPage.vue'
import { useLiveEvents } from '../../../src/admin/liveState'
import { keepFocus, nextRow } from '../../../src/admin/page'
import { revealFocus } from '../../../src/admin/revealFocus'
import { errorToast, infoToast, successToast } from '../../../src/admin/toasts'
import { EMPTY } from '../../../src/admin/units'
import { formatList } from '../../../src/format'
import { latestOnly } from '../../../src/admin/latest'

type Interaction = Schemas['InteractionBody']

// The pictures and the names VTuber Plus gives the faces (prototype .expr).
const FACE_ICONS = {
  joy: 'pi pi-face-smile',
  angry: 'pi pi-bolt',
  sorrow: 'pi pi-cloud',
  fun: 'pi pi-sun',
  surprised: 'pi pi-exclamation-circle',
  neutral: 'pi pi-replay',
}
const FACE_NAMES = { joy: 'Joy', angry: 'Angry', sorrow: 'Sorrow', fun: 'Fun', surprised: 'Surprised', neutral: 'Neutral' }

const { t } = useI18n()
const found = useTemplateRef<{ reveal: (match?: (i: Interaction) => boolean) => void }>('found')
const live = useLiveEvents()
const status = computed(() => live.value.avatar)
const hp = computed(() => live.value.hp)
const toast = useToast()
const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
// The page follows the face from `avatar.status`; a refusal (VTuber Plus just closed) shows as a toast.
async function express(expression: Schemas['Expression']) {
  // As in the single-file prototype: pressing the face already shown says nothing.
  if (expression === status.value?.expression) return
  try {
    await api(client.PUT('/api/admin/vtuber-plus/expression', { body: { expression } }))
    toast.add(expression === 'neutral' ? infoToast(t('avatar.faceReset')) : successToast(t('avatar.faceSent', { face: t(`avatar.face.${expression}`) })))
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

.app-head {
  display: flex;
  align-items: center;
  gap: 0.875rem;
  min-width: 0;
}

.app-head h3 {
  margin: 0;
  padding: 0;
}

.badge {
  display: grid;
  flex: none;
  place-items: center;
  width: 2.5rem;
  height: 2.5rem;
  border-radius: 6px;
}

.sub {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
  overflow-wrap: anywhere;
}

.dot {
  flex: none;
  width: 0.5rem;
  height: 0.5rem;
  border-radius: 50%;
  background: var(--p-surface-500);
}

.dot.on {
  background: var(--p-green-400);
}

.soon {
  border: 1px dashed var(--p-surface-600);
  opacity: 0.7;
}

/* Two columns only past the single-file prototype's 1100px step. */
@media (min-width: 1101px) {
  @container view (min-width: 64.0625rem) {
    .avatar .apps {
      grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    }
  }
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

.apps .tbl-top {
  padding: 1rem;
}

.health {
  display: grid;
  grid-template-columns: minmax(8rem, 12rem) minmax(0, 1fr);
  gap: 0.625rem 1.5rem;
  align-items: center;
  margin: 0;
  padding: 0 1rem 1rem;
}

.health dd {
  margin: 0;
}

@media (max-width: 900px) {
  .health {
    grid-template-columns: minmax(0, 1fr);
    gap: 0.25rem;
  }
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

.avatar section > .tbl-wrap {
  margin-top: 0.75rem;
}

.apps {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
}

:deep(.sec-top) {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem 1rem;
}

section > .tbl-head,
.sec-top .tbl-head {
  padding: 0;
}

.faces {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(min(8rem, 100%), 1fr));
  gap: 0.75rem;
  margin-top: 0.75rem;
}

@media (max-width: 600px) {
  .faces {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
}

.faces button {
  display: grid;
  justify-items: center;
  gap: 0.25rem;
  padding: 1rem 0.5rem;
  border: 2px solid transparent;
  border-radius: 6px;
  background: var(--p-surface-900);
  color: inherit;
  font: inherit;
  cursor: pointer;
}

.faces button[aria-pressed='true'] {
  border-color: var(--p-green-500);
}

.faces button:disabled {
  opacity: 0.5;
  cursor: default;
}

.faces i {
  color: var(--p-green-500);
  font-size: 1.5rem;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

.fixed-cols thead th:nth-child(1) {
  width: 12rem;
}

.fixed-cols thead th:nth-child(3) {
  width: 16rem;
}

.fixed-cols thead th:nth-child(4) {
  width: 6rem;
}

.fixed-cols thead th:nth-child(5) {
  width: 4rem;
}
</style>
