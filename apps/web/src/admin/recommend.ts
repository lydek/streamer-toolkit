import { computed } from 'vue'
import { errorMessage } from '../i18n'
import { api, client } from './api'
import { twitchOverview } from './status'
import { SCOPES } from './twitch'

/** Signed in without the shoutout permission: recommending a channel then only plays its clip. */
export const clipOnly = computed(() => twitchOverview.value?.status.state === 'signed_in' && !twitchOverview.value.scopes?.includes(SCOPES.shoutouts))

/** Sends the Twitch shoutout and the channel's clip, and says what came of each: Twitch refusing the shoutout still
 * plays the clip. */
export async function recommend(channel: string, t: (key: string, values?: Record<string, unknown>) => string) {
  const { shoutout, clipError, notRecorded } = await api(client.POST('/api/admin/shoutouts', { body: { channel: channel.trim() } }))
  const said: { text: string; error: boolean }[] = []
  if (notRecorded) said.push({ text: t('shoutouts.notRecorded'), error: true })
  if (shoutout.shoutoutError) said.push({ text: t('shoutouts.notSentReason', { reason: errorMessage(shoutout.shoutoutError) }), error: true })
  if (clipError) said.push({ text: t('shoutouts.noClipReason', { reason: errorMessage(clipError) }), error: true })
  if (!shoutout.shoutoutError) said.push({ text: t(shoutout.clip ? 'shoutouts.sentClip' : 'shoutouts.sent'), error: false })
  else if (shoutout.clip) said.push({ text: t('shoutouts.clipQueued'), error: false })
  return said
}
