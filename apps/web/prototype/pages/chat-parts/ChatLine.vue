<template>
  <!-- One chat message as the admin UI shows it (chat log page, docked panel); the display settings decide what shows.
       Viewer input only ever goes in as text ({{ }}) or as an attribute, never as markup. -->
  <!-- Focusable by a tap (not by Tab), so a touch screen shows the line's buttons only for the tapped line. -->
  <div ref="line" class="line" tabindex="-1" :class="[`style-${display.style}`, { highlighted: p.highlighted, 'from-shared': p.sharedFrom }]">
    <time v-if="display.time" :datetime="message.occurredAt">{{ clockText(message.occurredAt) }}</time>
    <!-- Shared chat: the channel the line came from, ahead of the viewer. -->
    <span v-if="p.sharedFrom" class="tag from" :title="t('chat.sharedFrom', { channel: p.sharedFrom.userName })">
      <ViewerAvatar class="from-avatar" :name="CHANNEL_INITIALS[p.sharedFrom.userName] ?? p.sharedFrom.userName" />{{ p.sharedFrom.userName }}
    </span>
    <ViewerAvatar v-if="display.avatars && !message.deleted" class="avatar" :name="demo.initial ?? p.userName" :url="avatar" :color="nameColor" />
    <!-- Twitch's badge images; one that fails to load (no network) shows its name instead. -->
    <template v-if="display.badges">
      <template v-for="b in badges" :key="`${b.setId}/${b.id}`">
        <span v-if="brokenBadges.has(b.url)" class="badge">{{ b.title }}</span>
        <img v-else class="badge-img" loading="lazy" :src="b.url" :alt="b.title" :title="b.title" @error="brokenBadges = new Set([...brokenBadges, b.url])" />
      </template>
    </template>
    <span v-if="ownBadge" class="badge">{{ t('chat.broadcaster') }}</span>
    <span class="name" :style="nameColor ? { color: nameColor } : undefined">{{ p.userName }}</span>
    <template v-if="display.badges">
      <RoleChip v-for="g in roles.slice(0, ROLES_SHOWN)" :key="g.name" class="role-chip" :name="g.name" :color="g.color" />
      <span v-if="roles.length > ROLES_SHOWN" class="more-roles" :title="formatList(roles.slice(ROLES_SHOWN).map((g) => g.name))"><span aria-hidden="true">+{{ roles.length - ROLES_SHOWN }}</span><span class="sr-only">{{ t('viewers.moreRoles', { n: roles.length - ROLES_SHOWN }) }}</span></span>
    </template>
    <span v-if="message.source === 'simulation'" class="tag" data-simulated>{{ t('chat.simulated') }}</span>
    <span v-if="p.firstChat" class="tag first">{{ t('chat.firstChat') }}</span>
    <span v-if="returningDays !== undefined" class="tag first" data-returning>{{ t('chat.returning', { n: returningDays }) }}</span>
    <span v-if="p.reply" class="tag">{{ t('chat.replyTo', { name: p.reply.userName }) }}</span>
    <span v-if="p.bits" class="tag bits">{{ t('chat.bits', { bits: p.bits }) }}</span><span class="gap">{{ ' ' }}</span><span
      v-if="message.deleted"
      class="deleted"
      >{{ t('chat.deleted') }}</span
    ><template v-else
      ><!-- Emotes as Twitch's images (the name on hover); one that fails to load shows its name. --><template
        v-for="(part, i) in parts"
        :key="i"
        ><img
          v-if="part.image && !brokenEmotes.has(part.image)"
          class="emote"
          loading="lazy"
          :src="part.image"
          :alt="part.text"
          :title="part.text"
          @error="brokenEmotes = new Set([...brokenEmotes, part.image])" /><template v-else>{{ part.text }}</template></template
    ></template>
    <span v-if="demo.demoEmote" class="emote demo-emote" role="img" :aria-label="t('chat.emote')"></span>
    <span v-if="(onMessage && (pinnable || moderate)) || onViewer" class="acts">
      <button v-if="onMessage && moderate" type="button" :aria-label="t('chat.reply')" :title="t('chat.reply')" @click="emit('reply', p.userName)">
        <i class="pi pi-reply" aria-hidden="true"></i>
      </button>
      <button v-if="onMessage && pinnable" type="button" :aria-label="t('chat.pin')" :title="t('chat.pin')" @click="emit('pin', message.id)">
        <i class="pi pi-thumbtack" aria-hidden="true"></i>
      </button>
      <button v-if="deletable" type="button" class="remove" :aria-label="t('chat.deleteMessage')" :title="t('chat.deleteMessage')" @click="emit('act', 'delete', message)">
        <i class="pi pi-trash" aria-hidden="true"></i>
      </button>
      <template v-if="onViewer">
        <button type="button" :aria-label="t('chat.timeout')" :title="t('chat.timeout')" @click="emit('act', 'timeout', message)">
          <i class="pi pi-clock" aria-hidden="true"></i>
        </button>
        <button type="button" :aria-label="t('chat.ban')" :title="t('chat.ban')" @click="emit('act', 'ban', message)">
          <i class="pi pi-ban" aria-hidden="true"></i>
        </button>
      </template>
    </span>
  </div>
</template>

<script setup lang="ts">
import { computed, shallowRef, useTemplateRef, watch } from 'vue'
import { useI18n } from 'vue-i18n'
import { avatars, badgeImages, chatDisplay as display } from '../../../src/admin/chatDisplay'
import type { LoggedChat } from '../../../src/admin/chatLog'
import { clockText } from '../../../src/admin/chatLogView'
import ViewerAvatar from '../../../src/admin/ViewerAvatar.vue'
import { keepFocus } from '../../../src/admin/page'
import RoleChip from '../viewers/RoleChip.vue'
import { viewers } from '../viewers/store'
import { emoteUrl } from '../../../src/emote'
import { formatList } from '../../../src/format'
import { ROLES_SHOWN } from '../../../src/overlay/chat/chat'

const props = defineProps<{ message: LoggedChat; nameColor?: string; broadcasterId?: string; pinnable?: boolean; moderate?: boolean; expired?: boolean }>()
const emit = defineEmits<{ pin: [messageId: string]; reply: [userName: string]; act: [action: 'delete' | 'timeout' | 'ban', message: LoggedChat] }>()
const { t } = useI18n()

const p = computed(() => props.message.payload)
const CHANNEL_INITIALS: Record<string, string> = { pianocat: '琴', nightowl_tw: '梟' }
// Demo-only fields of the fake history: the avatar's character and an emote with no image to load.
const demo = computed(() => p.value as { initial?: string; demoEmote?: boolean })
const returningDays = computed(() => props.message.returningDays ?? (p.value as { returningDays?: number }).returningDays)
// The custom roles the 身分組 page shows in chat.
const roles = computed(() => viewers.find((v) => v.name === p.value.userName)?.groups.filter((g) => g.show) ?? [])
const hasBadge = (id: string) => !!p.value.twitchBadges?.some((b) => b.setId === id)
// Twitch acts on neither the broadcaster nor their messages, and refuses to delete a moderator's; the broadcaster may still
// time out or ban a moderator.
const own = computed(() => (!!props.broadcasterId && p.value.userId === props.broadcasterId) || hasBadge('broadcaster'))
// Twitch can act only on its own channel's chat, not on simulated or shared-chat messages; once one is deleted, only on its
// viewer.
const ours = computed(() => props.message.source === 'twitch' && !p.value.sharedFrom)
const onMessage = computed(() => ours.value && !props.message.deleted)
const onViewer = computed(() => ours.value && props.moderate && !own.value)
const deletable = computed(() => props.moderate && onMessage.value && !props.expired && !own.value && !hasBadge('moderator') && !hasBadge('lead_moderator'))
// A button can go while it has the focus (another moderator deletes the message): the focus stays on the line.
const line = useTemplateRef<HTMLElement>('line')
watch([onMessage, deletable], () => {
  if (line.value?.contains(document.activeElement)) void keepFocus(() => line.value)
})
const avatar = computed(() => avatars.value.get(p.value.userId))
// Only badges whose image Twitch gave us (from its CDN); the rest show nothing.
const badges = computed(() =>
  (p.value.twitchBadges ?? []).flatMap((b) => {
    const image = badgeImages.value.get(`${b.setId}/${b.id}`)
    return image ? [image] : []
  }),
)
const brokenBadges = shallowRef(new Set<string>())
const brokenEmotes = shallowRef(new Set<string>())
// The text in parts, each emote with its image; a message without parts is its text.
const parts = computed(() =>
  p.value.fragments?.length
    ? p.value.fragments.map((f) => ({ text: f.text, image: f.type === 'emote' ? emoteUrl(f.emoteId) : undefined }))
    : [{ text: p.value.text, image: undefined }],
)
// The broadcaster's own lines are marked in words when no badge image says so.
const ownBadge = computed(
  () => !!props.broadcasterId && p.value.userId === props.broadcasterId && !badges.value.some((b) => b.setId === 'broadcaster'),
)
</script>

<style scoped>
.more-roles {
  color: var(--p-text-muted-color);
  font-size: 0.75rem;
  font-weight: 400;
  white-space: nowrap;
}

.from {
  display: inline-flex;
  align-items: center;
  gap: 0.25rem;
  margin-inline-end: 0.25rem;
  vertical-align: middle;
}

.from-avatar {
  --avatar-size: 1rem;
}

.demo-emote {
  display: inline-block;
  width: 1.25rem;
  height: 1.25rem;
  margin-inline-start: 0.25rem;
  border-radius: 4px;
  background: var(--p-yellow-400);
  vertical-align: text-bottom;
}

.line {
  position: relative;
  overflow-wrap: anywhere;
  line-height: 1.5;
}

/* Kept in the tab order so the keyboard can reach it; shown on hover or focus. */
.role-chip {
  margin-right: 0.375rem;
  /* The chip's smaller text sits about 1.5px below the name's centre when both share a baseline. */
  vertical-align: 0.125em;
}

.acts {
  position: absolute;
  /* No transform to centre it, and contained: with 1000 lines, either one slows every new message by a fifth. */
  inset-block: 0;
  right: 0.25rem;
  display: flex;
  align-items: center;
  gap: 0.125rem;
  contain: layout style;
  padding: 0.125rem;
  border-radius: 6px;
  background: var(--p-surface-700);
  opacity: 0;
  pointer-events: none;
}

/* Not every focus inside: a button pressed with the mouse keeps it, and would keep its line's buttons up. Not :has() on
   the line either: with up to 1000 lines it makes each new one slow. */
.line:hover .acts,
.acts:has(:focus-visible) {
  opacity: 1;
  pointer-events: auto;
}

.acts button {
  display: inline-grid;
  place-items: center;
  width: 1.75rem;
  height: 1.75rem;
  padding: 0;
  border: 0;
  border-radius: 4px;
  background: none;
  color: inherit;
  cursor: pointer;
}

.acts button:hover {
  background: var(--p-surface-600);
}

/* The button that removes the message keeps 12px clear of the ones beside it. */
.acts button.remove {
  margin-inline: 0.625rem;
}

.acts button:focus-visible {
  outline: 2px solid var(--p-primary-color);
}

/* Nothing hovers on a touch screen: the tapped line shows its buttons after its text. Until then they are only
   unseen, as with a mouse, so a keyboard or a screen reader still reaches them. */
@media (hover: none) {
  .line:focus-within .acts {
    opacity: 1;
    pointer-events: auto;
    position: static;
    display: inline-flex;
    margin-left: 0.375rem;
    vertical-align: middle;
  }
}

.line:focus {
  outline: none;
}

.style-compact {
  line-height: 1.3;
}

.style-comfortable {
  padding: 0.25rem 0;
}

/* Another channel's message in a shared chat: a stripe beside its channel tag. */
.from-shared {
  padding-left: 0.5rem;
  background: color-mix(in srgb, var(--p-teal-400) 7%, transparent);
  box-shadow: inset 3px 0 0 var(--p-teal-400);
}

.highlighted {
  border-left: 3px solid var(--p-primary-color);
  padding-left: 0.375rem;
}

time {
  margin-right: 0.375rem;
  color: var(--p-text-muted-color);
  font-variant-numeric: tabular-nums;
  font-size: 0.875em;
  /* The smaller text sits about 1px below the name's centre when both share a baseline. */
  vertical-align: 0.035em;
}

.avatar,
.badge-img {
  width: 1.125em;
  height: 1.125em;
  margin-right: 0.25rem;
  vertical-align: -0.2em;
}

.avatar {
  --avatar-size: 1.125em;
  /* Centred whatever it holds (an image sits on the baseline, the letter circle on its letter's), then nudged to the
     name's centre. A shift, not a margin, so the line's height does not change when the image loads. */
  vertical-align: middle;
  translate: 0 -0.125em;
}

/* An emote is as tall as the text around it, so lines never jump as images load. */
.emote {
  height: 1.5em;
  margin-block: -0.25em;
  vertical-align: middle;
}

.style-comfortable .avatar {
  --avatar-size: 1.5em;
  width: 1.5em;
  height: 1.5em;
}

.name {
  font-weight: 600;
}

/* The space between the name and the words, where the app has a colon. */
.gap {
  white-space: pre;
}

/* surface.950 on primary.400: 11:1. */
.badge {
  margin-inline-end: 0.25rem;
  padding: 0 0.375rem;
  border-radius: 6px;
  background: var(--p-primary-400);
  color: var(--p-surface-950);
  font-size: 0.875em;
}

.tag {
  margin-left: 0.375rem;
  padding: 0 0.375rem;
  border-radius: 999px;
  background: var(--p-surface-800);
  color: var(--p-text-muted-color);
  font-size: 0.75em;
}

/* The 300 shades: on the tag's surface-800 the 400s fall under 4.5:1 in light themes. */
.bits {
  color: var(--p-yellow-300);
}

.first {
  color: var(--p-green-300);
}

.deleted {
  color: var(--p-text-muted-color);
  font-style: italic;
}
</style>
