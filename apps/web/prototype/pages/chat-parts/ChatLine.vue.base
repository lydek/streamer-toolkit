<template>
  <!-- One chat message as the admin UI shows it (chat log page, docked panel); the display settings decide what shows.
       Viewer input only ever goes in as text ({{ }}) or as an attribute, never as markup. -->
  <div class="line" :class="[`style-${display.style}`, { highlighted: p.highlighted, 'from-shared': p.sharedFrom }]">
    <time v-if="display.time" :datetime="message.occurredAt">{{ clockText(message.occurredAt) }}</time>
    <ViewerAvatar v-if="display.avatars" class="avatar" :name="p.userName" :url="avatar" :color="nameColor" />
    <!-- Twitch's badge images; one that fails to load (no network) shows its name instead. -->
    <template v-if="display.badges">
      <template v-for="b in badges" :key="`${b.setId}/${b.id}`">
        <span v-if="brokenBadges.has(b.url)" class="badge">{{ b.title }}</span>
        <img v-else class="badge-img" loading="lazy" :src="b.url" :alt="b.title" :title="b.title" @error="brokenBadges = new Set([...brokenBadges, b.url])" />
      </template>
      <RoleChip v-for="role in p.customRoles?.slice(0, ROLES_SHOWN)" :key="role.id" class="custom-role" :name="role.name" :color="role.color" />
      <span v-if="p.customRoles && p.customRoles.length > ROLES_SHOWN" class="more-roles" :title="formatList(p.customRoles.slice(ROLES_SHOWN).map((g) => g.name))"><span aria-hidden="true">+{{ p.customRoles.length - ROLES_SHOWN }}</span><span class="sr-only">{{ t('viewers.moreRoles', { n: p.customRoles.length - ROLES_SHOWN }) }}</span></span>
    </template>
    <span v-if="ownBadge" class="badge">{{ t('chat.broadcaster') }}</span>
    <span class="name" :style="nameColor ? { color: nameColor } : undefined">{{ p.userName }}</span>
    <span v-if="message.source === 'simulation'" class="tag" data-simulated>{{ t('chat.simulated') }}</span>
    <span v-if="p.firstChat" class="tag first">{{ t('chat.firstChat') }}</span>
    <span v-if="message.returningDays !== undefined" class="tag first" data-returning>{{ t('chat.returning', { n: message.returningDays }) }}</span>
    <span v-if="p.sharedFrom" class="tag">{{ t('chat.sharedFrom', { channel: p.sharedFrom.userName }) }}</span>
    <span v-if="p.reply" class="tag">{{ t('chat.replyTo', { name: p.reply.userName }) }}</span>
    <span v-if="p.bits" class="tag bits">{{ t('chat.bits', { bits: p.bits }) }}</span>{{ t('app.colon') }}<span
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
    <!-- Twitch can pin only its own channel's messages: not simulated, shared-chat or deleted ones. -->
    <button
      v-if="pinnable && message.source === 'twitch' && !p.sharedFrom && !message.deleted"
      type="button"
      class="pin"
      :aria-label="t('chat.pin')"
      :title="t('chat.pin')"
      @click="emit('pin', message.id)"
    >
      <i class="pi pi-thumbtack" aria-hidden="true"></i>
    </button>
  </div>
</template>

<script setup lang="ts">
import { computed, shallowRef } from 'vue'
import { useI18n } from 'vue-i18n'
import { avatars, badgeImages, chatDisplay as display } from './chatDisplay'
import type { LoggedChat } from './chatLog'
import { clockText } from './chatLogView'
import RoleChip from './RoleChip.vue'
import ViewerAvatar from './ViewerAvatar.vue'
import { emoteUrl } from '../emote'
import { formatList } from '../format'
import { ROLES_SHOWN } from '../overlay/chat/chat'

const props = defineProps<{ message: LoggedChat; nameColor?: string; broadcasterId?: string; pinnable?: boolean }>()
const emit = defineEmits<{ pin: [messageId: string] }>()
const { t } = useI18n()

const p = computed(() => props.message.payload)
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

.line {
  position: relative;
  overflow-wrap: anywhere;
  line-height: 1.5;
}

/* Kept in the tab order so the keyboard can reach it; shown on hover or focus. */
.pin {
  position: absolute;
  top: 50%;
  right: 0;
  display: grid;
  place-items: center;
  width: 1.75rem;
  height: 1.75rem;
  padding: 0;
  border: 0;
  border-radius: 6px;
  background: var(--p-surface-700);
  color: var(--p-text-color);
  font-size: 0.8125rem;
  cursor: pointer;
  opacity: 0;
  pointer-events: none;
  transform: translateY(-50%);
}

/* Not every focus: a button pressed with the mouse keeps it, and would stay up. Not :has() on the line either: with up
   to 1000 lines it makes each new one slow. */
.line:hover .pin,
.pin:focus-visible {
  opacity: 1;
  pointer-events: auto;
}

.pin:focus-visible {
  outline: 2px solid var(--p-primary-color);
}

/* Nothing hovers on a touch screen. */
@media (hover: none) {
  .pin {
    position: static;
    display: inline-grid;
    margin-left: 0.375rem;
    opacity: 1;
    pointer-events: auto;
    transform: none;
    vertical-align: middle;
  }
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
.custom-role {
  margin-inline-end: 0.25rem;
}

/* The chip's smaller text sits about 1.5px below the name's centre when both share a baseline. */
.custom-role {
  vertical-align: 0.125em;
}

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
