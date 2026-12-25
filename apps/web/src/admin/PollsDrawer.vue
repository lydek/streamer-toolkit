<template>
  <AppDrawer id="polls" :title="title" full-page="/polls">
    <template #actions>
      <DrawerNotice />
    </template>
    <template #now>
      <p v-if="loadFailed" role="alert">{{ loadFailed }}</p>
      <p v-else-if="!contest">{{ t('app.loading') }}</p>
      <!-- Questions are Twitch text: text interpolation only. -->
      <div v-if="poll" class="row">
        <span ref="pollName" class="name" tabindex="-1" data-poll>
          <b>{{ poll.title }}</b> <span class="muted">{{ t(active ? 'polls.running' : `polls.status.${poll.status}`) }}</span>
        </span>
        <Button v-if="active" :label="t('polls.end')" data-end size="small" severity="secondary" :disabled="busy" @click="end" />
      </div>
      <p v-else-if="contest" class="muted">{{ t('polls.none.poll') }}</p>
      <p v-if="templatesFailed" role="alert">{{ templatesFailed }}</p>
      <template v-if="templates.length">
        <h3>{{ t('polls.saved') }}</h3>
        <!-- The first few: the full page has them all. -->
        <ul>
          <li v-for="(tpl, i) in templates.slice(0, 3)" :key="i" class="row">
            <span class="name">{{ tpl.title }}</span>
            <!-- The second press of a double click would end the poll the first one started. -->
            <Button
              :label="startLabel"
              :aria-label="t('app.labelled', { label: startLabel, value: tpl.title })"
              size="small"
              severity="secondary"
              :disabled="busy"
              @click="secondPress($event) || start(tpl)"
            />
          </li>
        </ul>
      </template>
      <h3 id="polls-drawer-new" ref="newHead" tabindex="-1">{{ t('polls.new') }}</h3>
      <form aria-labelledby="polls-drawer-new" @submit.prevent="startDraft">
        <InputText v-model="question" v-filled :aria-label="t('polls.question')" :placeholder="t('polls.question')" autocomplete="off" :maxlength="limits.polls.titleMax" required />
        <InputText
          v-for="(_, i) in choices"
          :key="i"
          v-model="choices[i]"
          v-filled
          :aria-label="t('polls.option', { n: i + 1 })"
          :placeholder="t('polls.option', { n: i + 1 })"
          autocomplete="off"
          :maxlength="limits.polls.choiceMax"
          required
        />
        <Button type="submit" :label="startLabel" :disabled="busy" />
      </form>
    </template>
  </AppDrawer>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import InputText from 'openvue/inputtext'
import { computed, ref, shallowRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import limits from '../api/limits.json'
import { errorMessage } from '../i18n'
import { ApiError, type Schemas, api, client } from './api'
import AppDrawer from './AppDrawer.vue'
import { useContest } from './contest'
import DrawerNotice from './DrawerNotice.vue'
import { useHomeDrawer } from './homeDrawer'
import { keepFocus, keepFocusWhile, secondPress } from './page'
import { startPoll } from './startPoll'
import { useReloadOnTwitchReady } from './useReloadOnTwitchReady'
import { vFilled } from './validity'

defineProps<{ title: string }>()
const { t } = useI18n()
const { busy, run, notify } = useHomeDrawer()
keepFocusWhile(() => busy.value)
const { contest, failed: loadFailed, set: show } = useContest()
const poll = computed(() => contest.value?.poll)
const active = computed(() => poll.value?.status === 'active')
const startLabel = computed(() => t(active.value ? 'polls.replace' : 'polls.start'))
const templates = shallowRef<Schemas['PollTemplate'][]>([])
const newHead = ref<HTMLElement>()
const pollName = ref<HTMLElement>()
const question = ref('')
// Two options for two minutes, what a quick question needs; the full page takes more.
const choices = ref(['', ''])
const SECONDS = 120

const { failed: templatesFailed } = useReloadOnTwitchReady(
  () => api(client.GET('/api/admin/polls/templates')),
  (list) => (templates.value = list),
)

const start = (body: Schemas['PollTemplate'], done?: () => void) =>
  run(async () => {
    const replaced = active.value ? poll.value : undefined
    // From the answers, not from what is shown: another poll can come on live before the new one fails.
    let ended = false
    try {
      await startPoll(body, poll.value ?? null, (c) => {
        ended = true
        show(c)
      })
    } catch (e) {
      // The running poll was ended for good before the new one failed: say both.
      if (!replaced || !ended) throw e
      const reason = e instanceof ApiError ? errorMessage(e.code, e.params) : String(e)
      return notify(t('polls.replaceFailed', { title: replaced.title, reason }), true)
    }
    done?.()
    // The button pressed now says 結束並開始, which the same key would press.
    void keepFocus(() => pollName.value)
    notify(t('polls.started'), false)
  })

function startDraft() {
  const sent = [question.value, ...choices.value]
  void start({ title: question.value.trim(), choices: choices.value.map((c) => c.trim()), seconds: SECONDS }, () => {
    // Twitch takes a moment: what was typed meanwhile is the next question.
    if ([question.value, ...choices.value].some((text, i) => text !== sent[i])) return
    question.value = ''
    choices.value = ['', '']
  })
}

// The poll can also end by itself, which takes away 結束 while it has the focus.
watch(active, (on) => {
  if (!on && document.activeElement?.matches('[data-end]')) void keepFocus(() => newHead.value)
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

.row > button {
  flex: none;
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
