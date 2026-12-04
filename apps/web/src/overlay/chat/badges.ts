import type { components } from '../../api/schema'
import { twitchImage } from '../checkin/checkin'
import type { ChatEvent } from './chat'

export type BadgeImage = components['schemas']['BadgeImage']
/** Badge images by `<setId>/<id>`. */
export type BadgeTable = ReadonlyMap<string, BadgeImage>

/** Not a Host event: the admin UI posts the badge images to a template preview, which cannot reach the Host. */
export type PreviewBadges = { type: 'preview.badges'; payload: BadgeImage[] }

/** At most one read of the badge images this often. */
export const BADGE_RETRY_MS = 60_000

const key = (b: { setId: string; id: string }) => `${b.setId}/${b.id}`

/** Only images on Twitch's CDN are ever shown. */
export const badgeTable = (list: BadgeImage[]): BadgeTable => new Map(list.filter((b) => twitchImage(b.url)).map((b) => [key(b), b]))

const sameTable = (a: BadgeTable, b: BadgeTable) =>
  a.size === b.size && [...a].every(([k, v]) => b.get(k)?.url === v.url && b.get(k)?.title === v.title)

/** A message's badge images in Twitch's order; one the table lacks shows nothing, as in the admin chat log. */
export const badgesOf = (m: ChatEvent, table: BadgeTable): BadgeImage[] =>
  (m.payload.twitchBadges ?? []).flatMap((b) => table.get(key(b)) ?? [])

/**
 * Reads the badge images from the Host's read-only overlay route once a message wears a badge the table lacks (the
 * first one, a sign-in meanwhile, a failed read), and anew once messages arrive for another channel: another account
 * signed in, and channels' subscriber badges share their keys.
 */
export function badgeReader(onTable: (table: BadgeTable) => void): (messages: ChatEvent[]) => void {
  let table: BadgeTable = new Map()
  let readAt = -Infinity
  let channel: string | undefined
  /** Counts channel switches, so an answer asked for before one is dropped. */
  let switches = 0
  return (messages) => {
    const latest = [...messages].reverse().find((m) => m.source === 'twitch' && m.payload.broadcasterId)?.payload.broadcasterId
    if (latest && latest !== channel) {
      // A first sign-in reads at once too, even right after a read that found nothing.
      readAt = -Infinity
      if (channel) {
        switches++
        onTable((table = new Map()))
      }
      channel = latest
    }
    if (Date.now() - readAt < BADGE_RETRY_MS) return
    if (messages.every((m) => (m.payload.twitchBadges ?? []).every((b) => table.has(key(b))))) return
    readAt = Date.now()
    const asked = switches
    void fetch('/api/overlay/chat/badges')
      .then((res) => (res.ok ? (res.json() as Promise<BadgeImage[]>) : []))
      .then((list) => {
        if (!list.length || asked !== switches) return
        const next = badgeTable(list)
        // The same images again (a badge Twitch does not list): nothing to redraw.
        if (!sameTable(table, next)) onTable((table = next))
      })
      // The Host is gone: a later message reads again.
      .catch(() => {})
  }
}
