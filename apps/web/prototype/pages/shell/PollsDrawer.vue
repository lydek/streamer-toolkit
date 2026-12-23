<template>
  <AppDrawer id="polls" :title="title" full-page="/polls">
    <template #actions>
      <DrawerNotice />
    </template>
    <template #now>
      <div v-if="poll" class="row">
        <span ref="pollName" class="name" tabindex="-1"><b>{{ poll.title }}</b> <span class="muted">{{ t(active ? 'polls.running' : `polls.status.${poll.status}`) }}</span></span>
        <Button v-if="active" :label="t('polls.end')" size="small" severity="secondary" :disabled="busy" @click="end" />
      </div>
      <p v-else class="muted">{{ t('polls.none.poll') }}</p>
      <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>
      <template v-if="templates.length">
        <h3>{{ t('polls.saved') }}</h3>
        <!-- The first few: the full page has them all. -->
        <ul>
          <li v-for="(tpl, i) in templates.slice(0, 3)" :key="i" class="row">
            <span class="name">{{ tpl.title }}</span>
            <Button :label="startLabel" :aria-label="t('polls.startNamed', { start: startLabel, title: tpl.title })" size="small" severity="secondary" :disabled="busy" @click="secondPress($event) || start(tpl)" />
          </li>
        </ul>
      </template>
      <h3 id="polls-drawer-new" ref="newHead" tabindex="-1">{{ t('polls.new') }}</h3>
      <form aria-labelledby="polls-drawer-new" @submit.prevent="startDraft">
        <InputText v-model="question" v-filled :aria-label="t('polls.question')" :placeholder="t('polls.question')" autocomplete="off" maxlength="60" required />
        <InputText v-for="(_, i) in choices" :key="i" v-model="choices[i]" v-filled :aria-label="t('polls.option', { n: i + 1 })" :placeholder="t('polls.option', { n: i + 1 })" autocomplete="off" maxlength="25" required />
        <Button type="submit" :label="startLabel" :disabled="busy" />
      </form>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { computed, ref, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { type Schemas, api, client } from '../../../src/admin/api'
import AppDrawer from '../../../src/admin/AppDrawer.vue'
import DrawerNotice from '../../../src/admin/DrawerNotice.vue'
import { useHomeDrawer } from '../../../src/admin/homeDrawer'
import { useLiveEvents } from '../../../src/admin/liveState'
import { keepFocus, keepFocusWhile, secondPress } from '../../../src/admin/page'
import { useReloadOnTwitchReady } from '../../../src/admin/useReloadOnTwitchReady'
import { vFilled } from '../../../src/admin/validity'
import { startPoll } from '../polls/startPoll'

defineProps<{ title: string }>()
const { t } = useI18n()
const { busy, run, notify } = useHomeDrawer()
keepFocusWhile(() => busy.value)
const poll = shallowRef<Schemas['ContestPayload']['poll']>()
const active = computed(() => poll.value?.status === 'active')
const startLabel = computed(() => t(active.value ? 'polls.replace' : 'polls.start'))
const templates = shallowRef<Schemas['PollTemplate'][]>([])
const newHead = ref<HTMLElement>()
const pollName = ref<HTMLElement>()
const question = ref('')
// Two options for two minutes, what a quick question needs; the full page takes more.
const choices = ref(['', ''])
const SECONDS = 120

// The Host keeps the contest in memory only: one started before the Host was is known once Twitch is asked.
const { failed: pollFailed, invalidate } = useReloadOnTwitchReady(
  () => api(client.GET('/api/admin/polls')),
  (c) => (poll.value = c.poll),
)
const { failed: templatesFailed } = useReloadOnTwitchReady(
  () => api(client.GET('/api/admin/polls/templates')),
  (list) => (templates.value = list),
)
const loadFailed = computed(() => pollFailed.value || templatesFailed.value)
function show(c: Schemas['ContestPayload']) {
  invalidate()
  poll.value = c.poll
}
useLiveEvents(2000, (msg) => {
  const last = msg.type === 'snapshot' ? msg.payload['twitch.contest'].at(-1)?.payload : msg.type === 'twitch.contest' ? msg.payload : undefined
  if (last) show(last)
})

const start = (body: Schemas['PollTemplate'], done?: () => void) =>
  run(async () => {
    await startPoll(body, poll.value ?? null, show)
    done?.()
    // Its button now says 結束並開始, which the same key would press.
    void keepFocus(() => pollName.value)
    notify(t('polls.started'), false)
  })

const startDraft = () =>
  start({ title: question.value.trim(), choices: choices.value.map((c) => c.trim()), seconds: SECONDS }, () => {
    question.value = ''
    choices.value = ['', '']
  })

const end = () =>
  run(async () => {
    show(await api(client.POST('/api/admin/polls/{id}/end', { params: { path: { id: poll.value!.id } } })))
    // The button went away with the running poll.
    void keepFocus(() => newHead.value)
  })
</script>

<style scoped>
h3 {
  margin: 0.75rem 0 0.375rem;
  font-size: 0.9375rem;
}

ul {
  display: grid;
  gap: 0.375rem;
  margin: 0;
  padding: 0;
  list-style: none;
}

.row {
  display: flex;
  align-items: center;
  gap: 0.75rem;
}

.name {
  min-width: 0;
  margin-right: auto;
  overflow-wrap: anywhere;
}

.muted {
  color: var(--p-text-muted-color);
}

form {
  display: grid;
  gap: 0.5rem;
}
</style>
