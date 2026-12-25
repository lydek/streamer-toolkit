<template>
  <!-- 投票與預測: Twitch's own polls and predictions, started and ended here; the live state arrives as
       `twitch.contest`. -->
  <!-- No header line: the old file has none here. -->
  <FullPage overlay="polls">
    <div class="polls">
      <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="reloadContest" />
      <div class="current">
        <section class="tbl-wrap" aria-labelledby="polls-poll">
          <div class="tbl-top">
            <div class="title">
              <div>
                <h3 id="polls-poll" class="tbl-head" tabindex="-1">{{ t('polls.kinds.poll') }}</h3>
                <span v-if="poll" class="sub" data-poll-state>
                  <span v-if="poll.status === 'active'" class="live-dot" aria-hidden="true"></span>{{ pollState }}
                </span>
              </div>
            </div>
            <Button v-if="poll?.status === 'active'" :label="t('polls.end')" severity="secondary" :disabled="busy" @click="endPoll" />
          </div>
          <div v-if="poll" class="result">
            <b>{{ poll.title }}</b>
            <div v-for="c in poll.choices" :key="c.id" class="bar" :data-choice="c.id">
              <span class="label">{{ c.title }}</span>
              <span class="track" aria-hidden="true"><i :style="{ width: `${percent(c.votes)}%` }"></i></span>
              <b>{{ percent(c.votes) }}%</b>
            </div>
            <span class="sub">{{ t('polls.voters', { n: totalVotes }) }}</span>
          </div>
          <div v-else class="empty"><i class="pi pi-chart-bar" aria-hidden="true"></i><b>{{ t('polls.none.poll') }}</b></div>
        </section>
        <section class="tbl-wrap" aria-labelledby="polls-prediction">
          <div class="tbl-top">
            <div class="title">
              <div>
                <h3 id="polls-prediction" class="tbl-head" tabindex="-1">{{ t('polls.kinds.prediction') }}</h3>
                <span v-if="prediction" class="sub" data-prediction-state>
                  <span v-if="prediction.status === 'active'" class="live-dot" aria-hidden="true"></span>{{ predictionState }}
                </span>
              </div>
            </div>
            <Button v-if="prediction?.status === 'active'" :label="t('polls.lock')" severity="secondary" :disabled="busy" @click="endPrediction({ action: 'lock' })" />
          </div>
          <div v-if="prediction" class="result">
            <b>{{ prediction.title }}</b>
            <div class="outcomes">
              <!-- Twitch's own colours: blue and pink for two outcomes, all blue for more. -->
              <div
                v-for="(o, i) in prediction.outcomes"
                :key="o.id"
                class="outcome"
                :class="{ won: o.id === prediction.winningOutcomeId, pink: prediction.outcomes.length === 2 && i === 1 }"
                :data-outcome="o.id"
              >
                <b>{{ o.title }}</b>
                <span class="sub">{{ t('polls.stake', { points: n(o.points), users: o.users }) }}</span>
                <!-- In the outcome's own card, so the two win buttons can't be swapped by a slip. -->
                <Button
                  v-if="prediction.status === 'locked'"
                  class="win"
                  :label="t('polls.wins', { name: o.title })"
                  severity="secondary"
                  :disabled="busy"
                  @click="ask(t('polls.resolveTitle', { name: o.title }), t('polls.resolveText'), t('polls.wins', { name: o.title }), { action: 'resolve', winning_outcome_id: o.id })"
                />
              </div>
            </div>
            <div v-if="prediction.status === 'active' || prediction.status === 'locked'" class="actions">
              <Button
                :label="t('polls.cancel')"
                text
                :disabled="busy"
                @click="ask(t('polls.cancelTitle'), t('polls.cancelText'), t('polls.cancel'), { action: 'cancel' })"
              />
            </div>
          </div>
          <div v-else class="empty"><i class="pi pi-chart-bar" aria-hidden="true"></i><b>{{ t('polls.none.prediction') }}</b></div>
        </section>
      </div>

      <FormPanel data-fields class="new" :heading="t('polls.new')">
        <template #aside>
          <SelectButton
            v-model="kind"
            :options="KINDS"
            :option-label="(k: Kind) => t(`polls.kinds.${k}`)"
            :allow-empty="false"
            :aria-label="t('polls.kind')"
          />
        </template>
        <FormRow :label="t('polls.question')" input-id="polls-question">
          <InputText
            id="polls-question"
            v-model="title" v-filled
            class="wide"
            :maxlength="kind === 'poll' ? limits.polls.titleMax : limits.polls.predictionTitleMax"
            :placeholder="t(kind === 'poll' ? 'polls.questionHint' : 'polls.predictionHint')"
          />
        </FormRow>
        <FormRow :label="t(kind === 'poll' ? 'polls.options' : 'polls.outcomes')" label-id="polls-options" top>
          <div class="options" role="group" aria-labelledby="polls-options">
            <span v-for="(_, i) in choices" :key="i" class="option">
              <InputText
                v-model="choices[i]" v-filled="enoughChoices ? false : undefined"
                :maxlength="limits.polls.choiceMax"
                :placeholder="t('polls.option', { n: i + 1 })"
                :aria-label="t('polls.option', { n: i + 1 })"
              />
              <Button
                v-if="choices.length > minChoices"
                icon="pi pi-times"
                text
                :aria-label="t('polls.removeOption', { n: i + 1 })"
                @click="choices.splice(i, 1)"
              />
            </span>
            <Button
              :label="kind === 'poll' ? t('polls.addOption', { max: limits.polls.choicesMax }) : t('polls.addOutcome', { max: limits.polls.outcomesMax })"
              icon="pi pi-plus"
              text
              :disabled="choices.length >= maxChoices"
              @click="choices.push('')"
            />
          </div>
        </FormRow>
        <FormRow :label="t(kind === 'poll' ? 'polls.duration' : 'polls.window')" input-id="polls-duration">
          <Select v-model="seconds" input-id="polls-duration" :aria-label="t(kind === 'poll' ? 'polls.duration' : 'polls.window')" :options="durations" option-label="label" option-value="value" />
        </FormRow>
        <template #foot>
          <span v-if="startBlocked" class="sub">{{ startBlocked }}</span>
          <template v-if="kind === 'poll'">
            <Button :label="t('polls.save')" icon="pi pi-bookmark" text :disabled="busy || !templates" @click="filled($event) && save()" />
            <Button :label="startLabel" :disabled="busy" @click="secondPress($event) || (filled($event) && start(draft()))" />
          </template>
          <Button v-else :label="t('polls.start')" :disabled="busy || predictionOn" @click="filled($event) && startPrediction()" />
        </template>
      </FormPanel>

      <section v-if="kind === 'poll'" class="tbl-wrap" aria-labelledby="polls-saved">
        <ShownList ref="savedList" head-class="tbl-top" :items="templates ?? []" :label="t('polls.searchSaved')" :text="savedText">
          <template #head>
            <h3 id="polls-saved" class="tbl-head" tabindex="-1">{{ t('polls.saved') }}</h3>
          </template>
          <template #default="{ items: shownTemplates }">
        <LoadFailed v-if="templatesFailed" :message="templatesFailed" @retry="reloadTemplates" />
        <template v-if="!templates">
          <p v-if="!templatesFailed" class="empty-cell">{{ t('app.loading') }}</p>
        </template>
        <div v-else-if="!templates.length" class="empty"><i class="pi pi-bookmark" aria-hidden="true"></i><b>{{ t('polls.noSaved') }}</b></div>
        <ul v-else class="saved">
          <li v-for="(tpl, at) in shownTemplates" :key="savedKeys[templates.indexOf(tpl)]">
            <button type="button" class="link" :title="t('polls.fill')" @click="fill(tpl)">{{ tpl.title }}</button>
            <span class="sub">{{ tpl.choices.join(' / ') }} · {{ duration(tpl.seconds) }}</span>
            <Button :label="startLabel" size="small" severity="secondary" :disabled="busy" :aria-label="t('polls.startNamed', { start: startLabel, title: tpl.title })" @click="secondPress($event) || start(tpl)" />
            <DeleteButton :label="t('polls.deleteSaved', { name: tpl.title })" :disabled="busy" @delete="remove(templates.indexOf(tpl), at)" />
          </li>
        </ul>
          </template>
        </ShownList>
      </section>
    </div>
    <AppDialog ref="confirmEl" class="sheet" aria-labelledby="polls-confirm-title" @close="onConfirmClose">
      <h2 id="polls-confirm-title">{{ confirm?.title }}</h2>
      <p>{{ confirm?.text }}</p>
      <div class="buttons sheet-actions">
        <Button :label="t('features.cancel')" text autofocus @click="confirmEl?.close()" />
        <Button :label="confirm?.ok" @click="confirmEl?.close('ok')" />
      </div>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import SelectButton from 'openvue/selectbutton'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { errorMessage } from '../../../src/i18n'
import type { Incoming } from '../../../src/overlay/chat/chat'
import LoadFailed from '../../../src/admin/LoadFailed.vue'
import DeleteButton from '../../../src/admin/DeleteButton.vue'
import AppDialog from '../../../src/admin/AppDialog.vue'
import { ApiError, type Schemas, api, client } from '../../../src/admin/api'
import limits from '../../../src/api/limits.json'
import FormPanel from '../../../src/admin/FormPanel.vue'
import FormRow from '../../../src/admin/FormRow.vue'
import FullPage from '../../../src/admin/FullPage.vue'
import { keepFocus, secondPress } from '../../../src/admin/page'
import { revealFocus } from '../../../src/admin/revealFocus'
import ShownList from '../../../src/admin/ShownList.vue'
import { shortClockText } from '../../../src/clock'
import { errorToast, infoToast, successToast } from '../../../src/admin/toasts'
import { useLiveEvents } from '../../../src/admin/liveState'
import { useReloadOnTwitchReady } from '../../../src/admin/useReloadOnTwitchReady'
import { filled, vFilled } from '../../../src/admin/validity'
import { WS_RETRY_MS } from '../../../src/overlay/socket'
import { startPoll } from './startPoll'

type Template = Schemas['PollTemplate']
type Kind = 'poll' | 'prediction'
type PredictionEnd = Schemas['PredictionEnd']
const KINDS: Kind[] = ['poll', 'prediction']
const DURATIONS = [60, 120, 180, 300, 600]
const WINDOWS = [30, 60, 120, 300, 600]

const { t, n } = useI18n()
const toast = useToast()
const contest = ref<Schemas['ContestPayload']>({ poll: null, prediction: null })
const poll = computed(() => contest.value.poll)
const prediction = computed(() => contest.value.prediction)
const predictionOn = computed(() => prediction.value?.status === 'active' || prediction.value?.status === 'locked')
const kind = ref<Kind>('poll')
const minChoices = computed(() => (kind.value === 'poll' ? limits.polls.choicesMin : limits.polls.outcomesMin))
const maxChoices = computed(() => (kind.value === 'poll' ? limits.polls.choicesMax : limits.polls.outcomesMax))
// Undefined until read: saving writes the whole list, so it waits for the saved one.
const templates = ref<Template[]>()
const busy = ref(false)
const title = ref('')
const choices = ref(['', ''])
const seconds = ref(120)
const now = ref(Date.now())
const ticker = setInterval(() => (now.value = Date.now()), 1000)
onBeforeUnmount(() => clearInterval(ticker))

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const duration = (s: number) => (s % 60 ? t('polls.seconds', { n: s }) : t('polls.minutes', { n: s / 60 }))
const durations = computed(() => (kind.value === 'poll' ? DURATIONS : WINDOWS).map((value) => ({ value, label: duration(value) })))
// A prediction takes up to 10 outcomes and stays open 30 s at least; switching keeps what still fits.
watch(kind, (k) => {
  if (k === 'poll') choices.value = choices.value.slice(0, limits.polls.choicesMax)
  // A prediction's question is shorter (45); the box shows what is kept.
  else title.value = title.value.slice(0, limits.polls.predictionTitleMax)
  if (!durations.value.some((d) => d.value === seconds.value)) seconds.value = 120
})
const totalVotes = computed(() => poll.value?.choices.reduce((sum, c) => sum + c.votes, 0) ?? 0)
const percent = (votes: number) => (totalVotes.value ? Math.round((votes / totalVotes.value) * 100) : 0)
const pollState = computed(() => {
  const p = poll.value
  if (!p) return ''
  if (p.status !== 'active') return t(`polls.status.${p.status}`)
  const time = shortClockText(Date.parse(p.endsAt) - now.value)
  return time ? t('polls.left', { time }) : t('polls.running')
})
const predictionState = computed(() => {
  const p = prediction.value
  if (!p) return ''
  if (p.status === 'active') {
    const time = shortClockText(Date.parse(p.locksAt) - now.value)
    return time ? t('polls.locksIn', { time }) : t('polls.betting')
  }
  if (p.status === 'resolved') {
    const winner = p.outcomes.find((o) => o.id === p.winningOutcomeId)?.title ?? ''
    return t('polls.predictionStatus.resolved', { name: winner })
  }
  return t(`polls.predictionStatus.${p.status}`)
})
const enoughChoices = computed(() => choices.value.filter((c) => c.trim()).length >= minChoices.value)

const { failed: loadFailed, invalidate: contestWritten, reload: reloadContest } = useReloadOnTwitchReady(
  () => api(client.GET('/api/admin/polls')),
  (c) => (contest.value = c),
)
const { failed: templatesFailed, invalidate: templatesWritten, reload: reloadTemplates } = useReloadOnTwitchReady(
  () => api(client.GET('/api/admin/polls/templates')),
  (list) => (templates.value = list),
)
// What the page writes itself is newer than any read still on its way.
function setContest(c: typeof contest.value) {
  contestWritten()
  contest.value = c
}
function setTemplates(list: typeof templates.value) {
  templatesWritten()
  templates.value = list
}

// The live result: the latest `twitch.contest`, in the snapshot after every (re)connect too.
useLiveEvents(WS_RETRY_MS, (msg: Incoming) => {
  if (msg.type === 'snapshot') {
    const last = msg.payload['twitch.contest'].at(-1)
    if (last) setContest(last.payload)
  } else if (msg.type === 'twitch.contest') {
    setContest(msg.payload)
  }
})

// Twitch runs one poll at a time: starting one ends the one still running, and the button says so.
const startLabel = computed(() => t(poll.value?.status === 'active' ? 'polls.replace' : 'polls.start'))
// Why 開始 is grey for a prediction: the running one has points at stake, so it is settled or cancelled first.
const startBlocked = computed(() => (kind.value === 'prediction' && predictionOn.value ? t('polls.predictionOn') : ''))
// A button that ends, starts or deletes goes away or turns grey: its section heading takes the focus so it is not lost to the page.
// Only when the focus was lost: a user who already moved on keeps theirs.
const focusHead = (id: string) =>
  nextTick(() => {
    const now = document.activeElement as HTMLButtonElement | null
    // The page heading is where a closing dialog leaves the focus when its opener is already grey (AppDialog).
    if (!now || now === document.body || !now.isConnected || now.disabled || now.matches('main h1')) document.getElementById(id)?.focus()
  })

const draft = (): Template => ({
  title: title.value.trim(),
  choices: choices.value.map((c) => c.trim()).filter(Boolean),
  seconds: seconds.value,
})

function fill(tpl: Template) {
  title.value = tpl.title
  choices.value = [...tpl.choices]
  seconds.value = tpl.seconds
}

async function run(action: () => Promise<void>) {
  busy.value = true
  try {
    await action()
  } catch (e) {
    toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
}

const start = (tpl: Template) =>
  run(async () => {
    await startPoll(tpl, poll.value, setContest)
    toast.add(successToast(t('polls.started')))
    void focusHead('polls-poll')
  })

const startPrediction = () =>
  run(async () => {
    const d = draft()
    setContest(await api(client.POST('/api/admin/predictions', { body: { title: d.title, outcomes: d.choices, seconds: d.seconds } })))
    toast.add(successToast(t('polls.predictionStarted')))
    void focusHead('polls-prediction')
  })

const endPrediction = (body: PredictionEnd) =>
  run(async () => {
    const id = prediction.value!.id
    const winner = body.action === 'resolve' ? prediction.value!.outcomes.find((o) => o.id === body.winning_outcome_id)?.title : undefined
    setContest(await api(client.POST('/api/admin/predictions/{id}/end', { params: { path: { id } }, body })))
    if (winner) toast.add(successToast(t('polls.won', { name: winner })))
    else if (body.action === 'cancel') toast.add(infoToast(t('polls.canceledDone')))
    void focusHead('polls-prediction')
  })

// Resolving pays out and canceling refunds, on Twitch and for good: each is confirmed first.
const confirmEl = ref<InstanceType<typeof AppDialog>>()
const confirm = ref<{ title: string; text: string; ok: string; end: PredictionEnd }>()
function ask(title: string, text: string, ok: string, end: PredictionEnd) {
  confirm.value = { title, text, ok, end }
  confirmEl.value!.open()
}
function onConfirmClose() {
  if (confirmEl.value?.returnValue === 'ok' && confirm.value) void endPrediction(confirm.value.end)
  confirm.value = undefined
}

const endPoll = () =>
  run(async () => {
    const id = poll.value!.id
    setContest(await api(client.POST('/api/admin/polls/{id}/end', { params: { path: { id } } })))
    // No toast: the card says so, and a toast would lie over the form the next poll is written in.
    void focusHead('polls-poll')
  })

const savedList = ref<{ reveal: (match: (tpl: Template) => boolean) => void }>()
// By content, so a row keeps its open 確定刪除 to itself when another one goes; the same poll saved twice counts up.
const savedKeys = computed(() => {
  const all = (templates.value ?? []).map((tpl) => JSON.stringify(tpl))
  return all.map((key, i) => `${all.slice(0, i).filter((k) => k === key).length} ${key}`)
})
const savedText = (tpl: Template) => [tpl.title, ...tpl.choices].join(' ')
const saveTemplates = (next: Template[], done?: string) =>
  run(async () => {
    setTemplates(await api(client.PUT('/api/admin/polls/templates', { body: next })))
    if (done) toast.add(successToast(done))
  })
// A new one goes last, past the rows the list draws.
function showSaved(had: number) {
  const list = templates.value
  if (!list || list.length <= had) return
  savedList.value?.reveal((tpl) => tpl === list[list.length - 1])
  void revealFocus(() => document.querySelector<HTMLElement>('.saved li:last-child .link'))
}
const save = async () => {
  const had = templates.value!.length
  await saveTemplates([...templates.value!, draft()], t('polls.savedDone'))
  showSaved(had)
}
/** `at`: its place among the rows shown. The row that takes it gets the focus, or the heading once none is left. */
const remove = async (i: number, at: number) => {
  await saveTemplates(templates.value!.filter((_, n) => n !== i))
  await keepFocus(() => {
    const rows = document.querySelectorAll<HTMLElement>('.saved .link')
    return rows[Math.min(at, rows.length - 1)] ?? document.getElementById('polls-saved')
  })
}
</script>

<style scoped>
.polls {
  display: grid;
  gap: 1rem;
}

#polls-question {
  width: 20rem;
  max-width: 100%;
}

.current {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 1rem;
}

/* Side by side as the old prototype: a wide window and a wide enough page. */
@media (min-width: 1101px) {
  @container view (min-width: 64.02rem) {
    .current {
      grid-template-columns: repeat(2, minmax(0, 1fr));
      align-items: stretch;
    }
  }
}

.current .tbl-wrap {
  margin-top: 0;
}

.result {
  display: grid;
  gap: 0.5rem;
  padding: 0.75rem 1rem 1rem;
}

.bar {
  display: grid;
  grid-template-columns: minmax(4rem, 10rem) minmax(0, 1fr) 3rem;
  gap: 0.75rem;
  align-items: center;
}

.bar .label {
  overflow-wrap: anywhere;
}

.track {
  height: 0.5rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  overflow: hidden;
}

.track i {
  display: block;
  height: 100%;
  background: var(--p-blue-400);
}

.bar b {
  text-align: end;
}

.tbl-head:focus {
  outline: none;
}

.sub {
  color: var(--p-text-muted-color);
  font-size: 0.8125rem;
}

.option > .p-inputtext {
  width: 20rem;
  max-width: 100%;
}

.options {
  display: grid;
  /* One column no wider than the form: an auto column grew to the 20rem boxes and pushed a 320px window sideways. */
  grid-template-columns: minmax(0, 1fr);
  gap: 0.5rem;
  justify-items: start;
}

/* Capped at the column, so the 20rem box shrinks on a narrow window. */
.option {
  display: inline-flex;
  gap: 0.25rem;
  align-items: center;
  max-width: 100%;
}

.option > .p-inputtext {
  min-width: 0;
}

.saved {
  margin: 0;
  padding: 0.25rem 1rem 0.75rem;
  list-style: none;
}

/* The question and its buttons on one line, the choices under them: beside a long question they had no width left. */
.saved li {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto;
  gap: 0.375rem 0.75rem;
  align-items: center;
  padding: 0.5rem 0;
}

.saved .link {
  justify-self: start;
  text-align: start;
  overflow-wrap: anywhere;
}

.saved .sub {
  grid-row: 2;
  grid-column: 1 / -1;
}

/* A phone has no room for the question beside its two buttons: they go under it. */
@media (max-width: 600px) {
  .saved li {
    grid-template-columns: minmax(0, 1fr) auto;
  }

  .saved .link {
    grid-column: 1 / -1;
  }
}

.outcomes {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(8rem, 1fr));
  gap: 0.5rem;
}

.title {
  display: flex;
  align-items: center;
  gap: 0.75rem;
  min-width: 0;
}

.live-dot {
  display: inline-block;
  width: 0.5rem;
  height: 0.5rem;
  margin-right: 0.375rem;
  border-radius: 50%;
  background: var(--p-red-400);
}

.outcome {
  --pc: var(--p-blue-400);
  box-shadow: inset 3px 0 0 var(--pc);
  display: grid;
  gap: 0.125rem;
  padding: 0.5rem 0.75rem;
  border: 1px solid var(--p-surface-700);
  border-radius: 6px;
}

.outcome.won {
  border-color: var(--p-primary-color);
}

.outcome.pink {
  --pc: var(--p-pink-400);
}

.outcome .win {
  margin-top: 0.375rem;
  border-color: var(--pc);
}

.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 0.5rem;
}

.link {
  padding: 0;
  border: 0;
  background: none;
  color: var(--p-primary-color);
  font: inherit;
  cursor: pointer;
}
</style>
