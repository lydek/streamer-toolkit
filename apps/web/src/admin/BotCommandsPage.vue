<template>
  <!-- 聊天機器人, two pages of one component: the commands the bot answers as the streamer, and the other features' commands
       (docs/modules/chat-bot.md). -->
  <FullPage :status="part === 'mine' && commands.length ? t('bot.commandsCount', { n: commands.length }) : undefined">
    <div class="bot">
      <LoadFailed v-if="loadFailed" :message="loadFailed" @retry="retry" />
      <p v-if="account?.state === 'expired'" class="banner warn" role="status" data-bot-expired>
        <i class="pi pi-exclamation-triangle" aria-hidden="true"></i>
        <span>{{ t('bot.account.expired') }}</span>
        <RouterLink to="/settings/connections#bot-account">{{ t('bot.account.connect') }}</RouterLink>
      </p>
      <BotRefusal v-else-if="account?.state === 'signed_in' && account.refusal" :refusal="account.refusal" :login="account.login" />
      <p v-if="dropped && part === 'mine'" class="note" data-dropped>{{ t('bot.dropped', { n: dropped }) }}</p>
      <section v-if="part === 'mine'" class="tbl-wrap" aria-labelledby="bot-commands">
        <ShownList ref="found" skip :items="commands" head-class="tbl-top" :label="t('shownList.search.commands')" :text="(c) => `!${c.name} ${[c.reply, ...c.more].join(' ')}`">
        <template #head>
          <h2 id="bot-commands" class="tbl-head">{{ t('bot.commands.heading') }}</h2>
        </template>
        <template #action>
          <VarHelp id="page-var-help" />
          <Button ref="addButton" :label="t('bot.commands.add')" icon="pi pi-plus" :disabled="commands.length >= limits.bot.commandsMax" @click="found?.reveal(), edit()" />
        </template>
        <template #default="{ items }">
        <BulkRows
          v-model:selected="picked"
          :items="items"
          :all="commands"
          :disable="(c) => api(client.PUT('/api/admin/bot/commands/{id}', { params: { path: { id: c.id } }, body: { ...body(c), enabled: false } }))"
          :remove="(c) => api(client.DELETE('/api/admin/bot/commands/{id}', { params: { path: { id: c.id } } }))"
          :reload="load"
        />
        <p v-if="!loaded && !loadFailed">{{ t('app.loading') }}</p>
        <div v-else-if="loaded && !commands.length" class="empty"><i class="pi pi-reply" aria-hidden="true"></i><b>{{ t('bot.commands.empty') }}</b></div>
        <table v-if="commands.length" class="fixed-cols table cmd">
          <thead>
            <tr>
              <th scope="col" class="w-name">
                <span class="pick">
                  <Checkbox
                    :model-value="items.length > 0 && items.every((x) => picked.has(x.id))"
                    :indeterminate="items.some((x) => picked.has(x.id)) && !items.every((x) => picked.has(x.id))"
                    binary
                    :aria-label="t('bulkRows.all')"
                    @update:model-value="(on: boolean) => pickAll(items, on)"
                  />
                  {{ t('bot.commands.name') }}
                </span>
              </th>
              <th scope="col">{{ t('bot.commands.reply') }}</th>
              <th scope="col" class="w-who">{{ t('bot.commands.allowed') }}</th>
              <th scope="col" class="w-cool">{{ t('bot.commands.cooldown') }}</th>
              <th scope="col" class="num w-on">{{ t('bot.commands.enabled') }}</th>
              <th scope="col" class="w-act"><span class="sr-only">{{ t('bot.commands.actions') }}</span></th>
            </tr>
          </thead>
          <tbody>
            <tr
              v-for="c in items"
              :key="c.id"
              v-memo="[c.name, c.reply, c.more, c.allowed, c.cooldown_seconds, c.viewer_cooldown_seconds, switches.of(c.id, c.enabled), picked.has(c.id), saving === c.id]"
              :data-command="c.id"
            >
              <th scope="row">
                <span class="pick">
                  <Checkbox :model-value="picked.has(c.id)" binary :aria-label="t('bulkRows.pick', { name: `!${c.name}` })" @update:model-value="(on: boolean) => pick(c.id, on)" />
                  <code>!{{ c.name }}</code>
                </span>
              </th>
              <td :data-label="t('bot.commands.reply')" class="reply">
                {{ c.reply }}
                <small v-if="c.more.length" class="note">{{ t('bot.commands.lines', { count: c.more.length + 1 }) }}</small>
              </td>
              <td :data-label="t('bot.commands.allowed')">{{ t(`commands.allowed.${c.allowed}`) }}</td>
              <td :data-label="t('bot.commands.cooldown')" class="quiet">{{ cooldowns(c) }}</td>
              <td :data-label="t('bot.commands.enabled')" class="num">
                <ToggleSwitch
                  :model-value="switches.of(c.id, c.enabled)"
                  :disabled="saving === c.id"
                  :aria-label="t('bot.commands.enableLabel', { name: c.name })"
                  @update:model-value="(on: boolean) => toggle(c, on)"
                />
              </td>
              <td class="num">
                <Button icon="pi pi-pencil" text :aria-label="t('bot.commands.editLabel', { name: c.name })" @click="edit(c)" />
              </td>
            </tr>
          </tbody>
        </table>
        <div class="tbl-foot">
          <span class="note">{{ t('bot.commands.note') }}</span>
        </div>
        </template>
        </ShownList>
      </section>
      <!-- 其他功能的指令: read-only here; each is changed on its own feature's page. -->
      <section v-if="part === 'others' && others" class="tbl-wrap" aria-labelledby="bot-others" data-others>
        <!-- The page's title says it already. -->
        <h2 id="bot-others" class="sr-only">{{ t('bot.commands.others') }}</h2>
        <div v-if="!others.length" class="empty"><i class="pi pi-list" aria-hidden="true"></i><b>{{ t('bot.commands.noOthers') }}</b></div>
        <ShownList v-else :items="others" head-class="tbl-top" :label="t('bot.commands.searchOthers')" :text="(o) => `!${o.name} ${owner(o.module).name}`">
          <template #default="{ items }">
            <table class="fixed-cols table other">
              <thead>
                <tr>
                  <th scope="col" class="w-name">{{ t('bot.commands.name') }}</th>
                  <th scope="col">{{ t('bot.commands.feature') }}</th>
                  <th scope="col" class="w-who">{{ t('bot.commands.allowed') }}</th>
                  <th scope="col" class="w-there"><span class="sr-only">{{ t('bot.commands.actions') }}</span></th>
                </tr>
              </thead>
              <tbody>
                <tr v-for="o in items" :key="`${o.module}:${o.name}`" :data-other="o.name">
                  <th scope="row"><code>!{{ o.name }}</code></th>
                  <td class="note">{{ owner(o.module).name }}</td>
                  <td :data-label="t('bot.commands.allowed')">{{ t(`commands.allowed.${o.allowed}`) }}</td>
                  <td class="num">
                    <span v-if="o.fixed" class="note">{{ t('bot.commands.fixed') }}</span>
                    <RouterLink v-else-if="owner(o.module).to" :to="owner(o.module).to!">{{ t('bot.commands.editThere', { feature: owner(o.module).name }) }}</RouterLink>
                  </td>
                </tr>
              </tbody>
            </table>
          </template>
        </ShownList>
      </section>
    </div>

    <AppDialog ref="dialog" class="sheet command-dialog" aria-labelledby="cmd-title" @close="reveal">
      <template v-if="!deleting">
        <h2 id="cmd-title">{{ t(editing ? 'bot.commands.editTitle' : 'bot.commands.addTitle') }}</h2>
        <form id="cmd-form" class="form-grid" @submit.prevent="clash || submit()">
          <div class="field span2">
            <label for="cmd-name">{{ t('bot.commands.name') }}</label>
            <InputText
              id="cmd-name"
              v-model="form.name" v-filled="clash?.text"
              :maxlength="limits.chat.commandNameMax + 1"
              placeholder="!discord"
              :invalid="!!clash"
              :aria-invalid="!!clash"
              :aria-describedby="clash ? 'cmd-name-clash' : undefined"
            />
            <p v-if="clash" id="cmd-name-clash" class="failed clash" role="alert">
              {{ clash.text }}
              <!-- No link: leaving the page would drop the replies already typed. -->
              <template v-if="clash.owner?.to">{{ t('bot.commands.editThere', { feature: clash.owner.name }) }}</template>
            </p>
          </div>
          <div class="field span2">
            <div class="reply-head">
              <label for="cmd-reply">{{ t('bot.commands.reply') }}</label>
              <VarHelp id="cmd-var-help" />
            </div>
            <ReplyLines :key="opened" v-model="replies" v-model:removed="removedLine" :known="knows(COMMAND_VARS, true, counters)" :max="limits.chat.messageMax" @field="field = $event" />
            <BotVarBar :field="field" :vars="COMMAND_VARS" in-dialog />
            <!-- Each on its own, as each is sent: together they would pass the length the Host takes. -->
            <div>
              <BotReplyCheck v-for="(line, i) in replies" :key="i" :message="{ template: line, viewer: t('bot.try.sampleViewer'), args: '' }" />
            </div>
          </div>
          <div class="field span2">
            <span id="cmd-try" class="sr-only">{{ t('bot.try.run') }}</span>
            <BotTryIt :key="opened" :template="replies[Number(field.split('-')[2] ?? 0)] ?? form.reply" command aria-labelledby="cmd-try" role="group" />
          </div>
          <div class="field span2">
            <label for="cmd-allowed">{{ t('bot.commands.allowed') }}</label>
            <Select v-model="form.allowed" input-id="cmd-allowed" :aria-label="t('bot.commands.allowed')" :options="allowedOptions" option-label="label" option-value="value" append-to="self" />
          </div>
          <div class="field">
            <label for="cmd-cooldown">{{ t('bot.commands.cooldown') }}</label>
            <Select v-model="form.cooldown_seconds" input-id="cmd-cooldown" :aria-label="t('bot.commands.cooldown')" :options="sharedOptions" option-label="label" option-value="value" append-to="self" />
          </div>
          <div class="field">
            <label for="cmd-viewer-cooldown">{{ t('bot.commands.viewerCooldown') }}</label>
            <Select v-model="form.viewer_cooldown_seconds" input-id="cmd-viewer-cooldown" :aria-label="t('bot.commands.viewerCooldown')" :options="viewerOptions" option-label="label" option-value="value" append-to="self" />
          </div>
        </form>
        <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
        <div class="buttons sheet-actions">
          <Button v-if="editing" :label="t('bot.commands.delete')" icon="pi pi-trash" severity="danger" text class="delete" @click="ask(true)" />
          <Button :label="t('features.cancel')" text @click="dialog?.close()" />
          <Button :label="t('bot.commands.save')" type="submit" form="cmd-form" :disabled="busy" />
        </div>
      </template>
      <template v-else>
        <h2 id="cmd-title">{{ t('bot.commands.deleteTitle', { name: editing?.name }) }}</h2>
        <p v-if="failed" class="failed" role="alert">{{ failed }}</p>
        <div class="buttons sheet-actions">
          <Button :label="t('features.cancel')" text autofocus @click="ask(false)" />
          <Button :label="t('bot.commands.delete')" severity="danger" :disabled="busy" @click="remove" />
        </div>
      </template>
    </AppDialog>
  </FullPage>
</template>

<script setup lang="ts">
import Button from 'openvue/button'
import Checkbox from 'openvue/checkbox'
import InputText from 'openvue/inputtext'
import Select from 'openvue/select'
import ToggleSwitch from 'openvue/toggleswitch'
import { useToast } from 'openvue/usetoast'
import { computed, nextTick, reactive, ref, useTemplateRef } from 'vue'
import { useI18n } from 'vue-i18n'
import ShownList from './ShownList.vue'
import BulkRows from './BulkRows.vue'
import LoadFailed from './LoadFailed.vue'
import { RouterLink } from 'vue-router'
import { errorMessage } from '../i18n'
import AppDialog from './AppDialog.vue'
import { ApiError, type Schemas, api, client } from './api'
import BotRefusal from './BotRefusal.vue'
import BotReplyCheck from './BotReplyCheck.vue'
import BotTryIt from './BotTryIt.vue'
import BotVarBar from './BotVarBar.vue'
import { COMMAND_VARS } from './botVars'
import FullPage from './FullPage.vue'
import ReplyLines from './ReplyLines.vue'
import VarHelp from './VarHelp.vue'
import { knows } from './varBlocks'
import { useCounterNames } from './counterNames'
import { twitchOverview } from './status'
import { errorToast } from './toasts'
import { revealFocus } from './revealFocus'
import { useSwitchValues } from './switchValues'
import { vFilled } from './validity'
import limits from '../api/limits.json'
import { keepFocus, keepFocusWhile, nextRow } from './page'
import { latestOnly } from './latest'

type Command = Schemas['BotCommandView']
type Body = Schemas['BotCommandBody']
const COOLDOWNS = [0, 10, 30, 60, 300]
const VIEWER_COOLDOWNS = [0, 30, 60, 300, 600, 3600]
const ALLOWED: Schemas['Allowed'][] = ['everyone', 'subscriber', 'vip', 'moderator']

const { t } = useI18n()
const counters = useCounterNames()
const found = useTemplateRef<{ reveal: (match?: (c: Command) => boolean) => void }>('found')
const toast = useToast()
// The commands made here (/commands) or the other features' (/commands-other). One instance serves both, so both read everything.
withDefaults(defineProps<{ part?: 'mine' | 'others' }>(), { part: 'mine' })
const commands = ref<Command[]>([])
const others = ref<Schemas['OtherCommandView'][]>()
const dropped = ref(0)
const loadFailed = ref('')
const account = computed(() => twitchOverview.value?.bot_account)
const busy = ref(false)
// The row whose save is under way: only its switch is greyed, so the other rows are not drawn again.
const saving = ref('')
keepFocusWhile(() => saving.value || busy.value)
const picked = ref(new Set<string>())
const pick = (id: string, on: boolean) => void (on ? picked.value.add(id) : picked.value.delete(id))
const pickAll = (rows: readonly { id: string }[], on: boolean) => rows.forEach((x) => pick(x.id, on))
const failed = ref('')
const dialog = ref<InstanceType<typeof AppDialog>>()
const addButton = ref<{ $el: HTMLElement }>()
const editing = ref<Command>()
const deleting = ref(false)
// The command just added, shown once the dialog has closed.
let added = ''
function reveal() {
  // Read before the reset: revealFocus looks the row up only after the next tick.
  const id = added
  added = ''
  if (!id) return
  found.value?.reveal((c) => c.id === id)
  void revealFocus(() => document.querySelector<HTMLElement>(`[data-command="${id}"] td:last-child button`))
}
// 試試看 starts afresh each time the dialog opens.
const opened = ref(0)
const removedLine = ref<{ at: number; text: string }>()
const blank: Body = { name: '', reply: '', more: [], allowed: 'everyone', cooldown_seconds: 30, viewer_cooldown_seconds: 0, enabled: true }
const form = reactive<Body>({ ...blank })
const replies = computed({
  get: () => [form.reply, ...(form.more ?? [])],
  set: ([first = '', ...rest]: string[]) => Object.assign(form, { reply: first, more: rest }),
})
/** The sentence the chips insert into and 試試看 fills. */
const field = ref('cmd-reply')

const message = (e: unknown) => (e instanceof ApiError ? errorMessage(e.code, e.params) : String(e))
const cooldown = (s: number) =>
  !s ? t('bot.commands.noCooldown') : s % 60 ? t('bot.seconds', { n: s }) : s % 3600 ? t('bot.minutes', { n: s / 60 }) : t('bot.hours', { n: s / 3600 })
const cooldowns = (c: Command) =>
  c.viewer_cooldown_seconds
    ? `${cooldown(c.cooldown_seconds)} · ${t('bot.commands.perViewer', { time: cooldown(c.viewer_cooldown_seconds) })}`
    : cooldown(c.cooldown_seconds)
// A command's own cooldown stays a choice even when it is not one of the usual ones.
const options = (usual: number[], own: number) =>
  [...new Set([...usual, own])].sort((a, b) => a - b).map((value) => ({ value, label: cooldown(value) }))
const sharedOptions = computed(() => options(COOLDOWNS, form.cooldown_seconds))
const viewerOptions = computed(() => options(VIEWER_COOLDOWNS, form.viewer_cooldown_seconds))
const allowedOptions = computed(() => ALLOWED.map((value) => ({ value, label: t(`commands.allowed.${value}`) })))
const body = ({ name, reply, more, allowed, cooldown_seconds, viewer_cooldown_seconds, enabled }: Command): Body =>
  ({ name, reply, more, allowed, cooldown_seconds, viewer_cooldown_seconds, enabled })

// Where each feature's command is changed. SO's names are fixed, and the song request command has no setting yet.
const OWNER_PAGES: Record<string, string> = { checkin: '/checkin-rules', counter: '/counters' }
const owner = (module: string) => ({ name: t(`bot.owners.${module}`), to: OWNER_PAGES[module] })

const bare = (name: string) => name.trim().replace(/^!/, '')
/** Why the dialog's name cannot be saved: another command has it. The Host checks again. */
const clash = computed(() => {
  const name = bare(form.name)
  const same = (other: string) => other.toLowerCase() === name.toLowerCase()
  if (!name) return undefined
  const taken = others.value?.find((o) => same(o.name))
  if (taken) {
    const feature = owner(taken.module)
    const text = t(taken.fixed ? 'bot.commands.takenFixed' : 'bot.commands.takenBy', { name: `!${name}`, feature: feature.name })
    return { text, owner: taken.fixed ? undefined : feature }
  }
  const mine = commands.value.some((c) => c.id !== editing.value?.id && same(c.name))
  return mine ? { text: t('bot.commands.takenHere', { name: `!${name}` }), owner: undefined } : undefined
})

// The dialog stays open while its content swaps, so `autofocus` does not fire again: the confirmation opens on 取消, going back lands on 刪除.
function ask(on: boolean) {
  deleting.value = on
  void nextTick(() => document.querySelector<HTMLElement>(on ? '.command-dialog [autofocus]' : '.command-dialog .delete')?.focus())
}

const loaded = ref(false)
const load = latestOnly(
  () => Promise.all([api(client.GET('/api/admin/bot/commands')), api(client.GET('/api/admin/bot/other-commands'))]),
  ([own, elsewhere]) => {
    commands.value = own
    others.value = elsewhere
    loaded.value = true
    loadFailed.value = ''
  },
)
/** Also after a write: a list that cannot be read again says so itself, and never that the write failed. */
const retry = () => load().catch((e: unknown) => (loadFailed.value = message(e)))

function edit(c?: Command) {
  editing.value = c
  // The box shows the command as it is typed in chat; the Host strips the "!".
  Object.assign(form, c ? { ...body(c), name: `!${c.name}` } : blank)
  field.value = 'cmd-reply'
  deleting.value = false
  failed.value = ''
  opened.value++
  removedLine.value = undefined
  dialog.value!.open()
}

/** `same`: whether the dialog it was sent from is still on screen; a row's own switch has none. */
async function save(id: string | undefined, next: Body, same = () => false) {
  busy.value = true
  saving.value = id ?? ''
  failed.value = ''
  try {
    const saved = await api(
      id
        ? client.PUT('/api/admin/bot/commands/{id}', { params: { path: { id } }, body: next })
        : client.POST('/api/admin/bot/commands', { body: next }),
    )
    await retry()
    if (!id) added = saved.id
    return true
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
    return false
  } finally {
    busy.value = false
    saving.value = ''
  }
}

const switches = useSwitchValues()
// A click while another row saves is ignored; the switch goes back to what is stored.
const toggle = (c: Command, on: boolean) => switches.click(c.id, on, async () => void (!busy.value && (await save(c.id, { ...body(c), enabled: on }))))

async function submit() {
  const same = dialog.value!.session()
  const id = editing.value?.id
  // The switch may have been changed since the dialog opened.
  const enabled = commands.value.find((c) => c.id === id)?.enabled ?? form.enabled
  if (!(await save(id, { ...form, enabled }, same))) return
  if (same()) dialog.value?.close()
  else reveal()
}

async function remove() {
  const id = editing.value!.id
  const same = dialog.value!.session()
  const next = nextRow('[data-command]', document.querySelector(`[data-command="${id}"]`))
  busy.value = true
  try {
    await api(client.DELETE('/api/admin/bot/commands/{id}', { params: { path: { id } } }))
    if (same()) dialog.value?.close()
    await retry()
  } catch (e) {
    if (same()) failed.value = message(e)
    else toast.add(errorToast(message(e)))
  } finally {
    busy.value = false
  }
  await keepFocus(() => next()?.querySelector<HTMLElement>('td:last-child button') ?? addButton.value?.$el)
}

void retry()
void api(client.GET('/api/admin/bot/status')).then((s) => (dropped.value = s.dropped), () => {})
</script>

<style scoped>
.bot {
  max-width: 72rem;
}

.pick {
  display: flex;
  align-items: center;
  gap: 0.5rem;
  min-width: 0;
}

.table.cmd code {
  overflow-wrap: anywhere;
}

.w-name {
  width: 11rem;
}

.w-who {
  width: 6.5rem;
}

.w-cool {
  width: 10rem;
}

.w-on {
  width: 5rem;
}

.w-act {
  width: 3.5rem;
}

.w-there {
  width: 12rem;
}

/* The help button sits on the label's line without making it taller. */
.reply-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.reply-head :deep(.var-help-open) {
  padding-block: 0;
}

.reply {
  min-width: 8rem;
  overflow-wrap: anywhere;
  white-space: pre-wrap;
}

.num {
  text-align: end;
}

.note {
  color: var(--p-text-muted-color);
  font-size: 0.875rem;
}

/* A narrow row: command, reply, switch over who, cooldown, edit; no column names. Narrower still
   (a phone at large text) the reply would be left a letter or two, so the rows are the shared cards. */
@container view (max-width: 45rem) and (min-width: 20rem) {
  .table.cmd tbody tr[data-command] {
    display: grid;
    grid-template-columns: 7rem minmax(0, 1fr) auto;
    align-items: center;
    gap: 0.25rem 0.75rem;
  }

  .table.cmd tbody tr[data-command] > * {
    display: block;
    grid-column: auto;
  }

  .table.cmd tbody tr > ::before {
    content: none;
  }

  .table.cmd tbody tr > :nth-child(1) {
    grid-area: 1 / 1;
  }

  .table.cmd tbody tr > :nth-child(2) {
    grid-area: 1 / 2;
    text-align: start;
  }

  .table.cmd tbody tr > :nth-child(3) {
    grid-area: 2 / 1;
    color: var(--p-text-muted-color);
  }

  .table.cmd tbody tr > :nth-child(4) {
    grid-area: 2 / 2;
  }

  .table.cmd tbody tr > :nth-child(5) {
    grid-area: 1 / 3;
  }

  .table.cmd tbody tr > :nth-child(6) {
    grid-area: 2 / 3;
  }
}

.command-dialog {
  width: min(38rem, calc(100vw - 2rem));
}

.quiet {
  color: var(--p-text-muted-color);
}

.tbl-foot .note {
  font-size: 1rem;
}

.table td.num a {
  font-weight: 600;
  text-decoration: none;
}

.clash {
  margin: 0.25rem 0 0;
}

.delete {
  margin-inline-end: auto;
}

.failed {
  color: var(--p-red-400);
}
</style>
