import { i18n } from '../i18n'
import type { Schemas } from './api'
import type { Line } from './tiles'

export type FeedItem = Schemas['FeedItem']

/** Who did what, e.g. "阿凱 送了 3 份訂閱！". Names are viewer text: show them as text only. */
export function feedText(item: FeedItem): string {
  const { t } = i18n.global
  const name = item.viewer ?? t('alerts.anonymous')
  const e = item.event
  switch (e.kind) {
    case 'alert': {
      const n = e.amount ?? 0
      return t(`alerts.text.${e.alert}`, { name, months: n, count: n, bits: n, viewers: n })
    }
    case 'redemption':
      return t('feed.redemption', { name, reward: e.reward })
    case 'checkin':
      return t(e.trigger === 'simulation' ? 'feed.card' : 'feed.checkin', { name })
  }
}

/** What it set off and what became of it, e.g. "音效「Bell」：已播"; empty when this launch does not know. */
export function feedResult(item: FeedItem): string {
  const { t } = i18n.global
  const r = item.result
  if (!r) return ''
  const what =
    r.triggered === 'sound'
      ? t('feed.triggered.sound', { sound: r.sound ?? '' })
      : r.triggered === 'media'
        ? t('feed.triggered.media', { media: r.media ?? '' })
        : t(`feed.triggered.${r.triggered}`)
  const outcome = t(`feed.outcome.${r.outcome}`)
  return t('feed.result', { what, outcome: r.reason ? t('feed.because', { outcome, reason: t(`feed.reason.${r.reason}`) }) : outcome })
}

const NOT_SHOWN: Schemas['FeedOutcome'][] = ['sound_missing', 'off_air', 'declined', 'queue_full']

/** The alert to offer a replay of: one that did not play as it should, unless the streamer stopped it. Sounds, cards and
 *  videos have no replay. */
export const alertToReplay = (item: FeedItem) =>
  item.event.kind === 'alert' && item.result?.triggered === 'alert' && NOT_SHOWN.includes(item.result.outcome) ? item.id : null

/** The Host lists at most this many feed items. */
const FEED_MAX = 50

/** The home tile: how many items are listed ("50+" when the list is full) and the latest. */
export function feedTile(items: FeedItem[]): Line {
  const { t } = i18n.global
  if (!items.length) return { state: 'ready', text: t('feed.empty') }
  const n = items.length
  return {
    state: 'ready',
    num: n >= FEED_MAX ? `${FEED_MAX}+` : String(n),
    unit: t('home.units.feed'),
    text: t('home.latest', { text: feedText(items[0]) }),
  }
}

/** The live messages after which the feed may have changed. */
export const changesFeed = (type: string) =>
  [
    'snapshot',
    'alert.received',
    'alert',
    'redemption.changed',
    'checkin.changed',
    'checkin.stamped',
    'sound.play',
    'presentation.queue',
  ].includes(type)

/** Live messages after which the latest stream's credits may have changed: a new event, a song request, or the stream
 *  starting or ending. Chat is left out (too often); the drawer reads them again when it opens. */
export const changesCredits = (type: string) => changesFeed(type) || type === 'songs.changed' || type === 'stream.status'
