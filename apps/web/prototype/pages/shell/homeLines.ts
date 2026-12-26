import { alertTitle } from '../../../src/overlay/alerts/alerts'
import type { Schemas } from '../../../src/admin/api'
import { timerDue } from '../../../src/admin/botVars'
import { counterTile } from '../../../src/admin/counters'
import { type FeedItem, feedTile } from '../../../src/admin/feed'
import { type Line, TILES } from '../../../src/admin/tiles'
import type { HomeLists } from '../../../src/admin/homeLists'
import { type LiveState } from '../../../src/admin/liveState'
import { FEATURES } from '../../../src/admin/features'
import { GROUPS } from '../../../src/admin/tabs'
import { playerLine } from '../../../src/admin/music'
import { subjectText } from '../../../src/admin/queue'
import type { RedemptionRecord } from '../../../src/admin/redemptions'
import { MASKED } from '../../../src/admin/units'
import { formatNumber, formatList } from '../../../src/format'

/*
 * The home tiles' one-line summaries that depend only on what they are given (the page passes `t`). The ones that
 * read the page's own state (本場直播, 音訊混音) stay in HomeView.
 */
type T = (key: string, values?: Record<string, unknown>) => string
type Loaded<V> = { state: 'loading' | 'failed' } | ({ state: 'ready' } & V)

export const count = formatNumber

export function checkinLine(c: Loaded<{ today: Schemas['CheckinToday'] }>, t: T): Line {
  if (c.state !== 'ready') return { state: c.state }
  const last = c.today.recent[0]
  return {
    state: 'ready',
    num: count(c.today.count),
    unit: t('home.units.checkin'),
    text: last ? t('home.latest', { text: last.user_name }) : t('checkin.page.empty'),
  }
}

export function sceneLine(obs: { scene?: string | null; scenes: unknown[] } | undefined, t: T): Line {
  if (!obs?.scene) return { state: 'ready', text: t('scene.notConnected') }
  return { state: 'ready', num: obs.scene, text: t('home.sceneCount', { n: obs.scenes.length }) }
}

export function bgmLine(p: Schemas['BgmPlayerPayload'], playlists: Schemas['MusicPlaylist'][], t: T): Line {
  if (!p.track || p.state === 'stopped' || !p.onAir) return { state: 'ready', text: playerLine(p) }
  const name = playlists.find((l) => l.id === p.playlist)?.name
  const order = t(p.shuffle ? 'music.rules.shuffle' : 'music.rules.inOrder')
  const text = [p.state === 'paused' ? t('music.player.pausedShort') : null, name, order].filter(Boolean).join(' · ')
  return { state: 'ready', num: p.track.title, text }
}

/** The 畫面工具 tile: whether the break card is on screen. */
export function breakLine(card: Schemas['BreakPayload'], t: T): Line {
  if (!card.shown) return { state: 'ready', num: t('appBar.tile.breakHidden'), text: t('screenTools.break.hidden') }
  return { state: 'ready', num: t('screenTools.break.shownShort'), text: card.text || t('screenTools.break.heading') }
}

function withWarnings(line: Line, w: LiveState['warnings'], t: T): Line {
  if (line.state !== 'ready' || !w) return line
  return { ...line, text: t('appBar.tile.warnings', { n: [w.twitch, w.mic, w.chatOverlay].filter(Boolean).length }) }
}

function alertLine(p: Schemas['AlertPayload'], t: T): string {
  return p.kind === 'subscribe' && p.tier ? t('appBar.tile.subscribed', { name: p.userName, tier: p.tier }) : alertTitle(p)
}

/** The small 呈現佇列 tile: how many wait on every overlay together, and what plays. */
export function queueLine(queues: Schemas['QueueStatus'][] | undefined, t: T): Line {
  if (!queues) return { state: 'loading' }
  // The old tile words an alert as 阿凱訂閱特效; its lists say 特效「阿凱 訂閱了」 (queue.item).
  const playing = queues.flatMap((q) => {
    if (!q.current) return []
    const subject = q.current.subject
    const what = subject.kind === 'alert' && subject.alert === 'subscribe' ? t('appBar.tile.subAlert', { viewer: subject.viewer }) : subjectText(subject)
    return [`${what} · ${t('appBar.tile.seconds', { n: Math.round(q.current.showMs / 1000) })}`]
  })
  const text = playing.length ? t('app.labelled', { label: t('queue.playing'), value: formatList(playing) }) : t('home.queueIdle')
  const waiting = queues.reduce((n, q) => n + q.waiting.length, 0)
  return { state: 'ready', num: count(waiting), unit: t('home.units.queue'), text }
}

export function recentLine(r: Loaded<{ items: RedemptionRecord[] }>, t: T): Line {
  if (r.state !== 'ready') return { state: r.state }
  const last = r.items[0]
  if (!last) return { state: 'ready', text: t('redemption.empty') }
  return {
    state: 'ready',
    num: count(r.items.length),
    unit: t('home.units.redemption'),
    text: t('app.labelled', { label: last.user_name, value: last.reward_title }),
  }
}

/** The 感謝名單 tile: how many viewers the latest stream has to thank, and whether it is this one or the last. */
export function creditsLine(c: Loaded<{ credits: Schemas['Credits'] | null }>, t: T): Line {
  if (c.state !== 'ready') return { state: c.state }
  if (!c.credits) return { state: 'ready', text: t('credits.noStream') }
  return {
    state: 'ready',
    num: count(c.credits.total),
    unit: t('home.units.credits'),
    // The old file's tile says what the list pairs with, not which stream it is from.
    text: t('home.creditsHint'),
  }
}

/** The 點歌 tile: how many wait to be sung, and the song being sung. */
export function songsLine({ songs }: HomeLists, t: T): Line {
  if (!songs) return { state: 'ready', text: t('songs.tile') }
  const text = songs.singing ? t('app.labelled', { label: t('songs.now'), value: songs.singing.title }) : t('songs.nothingNow')
  return { state: 'ready', num: count(songs.queued.length), unit: t('home.units.songs'), text }
}

/** The 指令 tile: how many commands there are, and when the next timed message goes out (only while live). */
export function commandsLine({ commands, timers }: HomeLists, t: T): Line {
  if (!commands) return { state: 'ready', text: t('bot.tile') }
  const [next] = (timers ?? []).flatMap((tm) => (tm.enabled && tm.next_at ? [tm.next_at] : [])).sort((a, b) => Date.parse(a) - Date.parse(b))
  const text = next ? t('app.labelled', { label: t('home.nextTimer'), value: timerDue(next, t) }) : t('bot.tile')
  return { state: 'ready', num: count(commands.length), unit: t('home.units.commands'), text }
}

/** The 獎勵 tile: how many viewers can redeem now, and which are paused. */
export function rewardsLine({ rewards }: HomeLists, t: T): Line {
  if (!rewards) return { state: 'ready', text: t('rewards.tile') }
  const on = rewards.filter((r) => r.is_enabled)
  const paused = on.filter((r) => r.is_paused)
  const text = paused.length ? t('app.labelled', { label: t('rewards.pausedTag'), value: formatList(paused.map((r) => r.title)) }) : t('rewards.tile')
  return { state: 'ready', num: count(on.length - paused.length), unit: t('home.units.rewards'), text }
}

/** The 虛擬形象 tile: the face on now, and VTuber Plus's connection and health. Its face is not known while not connected. */
export function avatarLine({ avatar, hp }: LiveState, t: T): Line {
  const app = (value: string) => t('app.labelled', { label: t('avatar.apps.vtuberPlus'), value })
  if (!avatar?.connected) return { state: 'ready', text: app(t('avatar.notConnected')) }
  const health = hp == null ? [] : [t('app.labelled', { label: t('avatar.health'), value: count(hp) })]
  return { state: 'ready', num: t(`avatar.face.${avatar.expression}`), text: [app(t('home.status.connected')), ...health].join(' · ') }
}

/** What the tiles' lines are drawn from; 本場直播, 本場摘要 and 音訊混音 come ready-made from the page. */
export interface TileData {
  live: LiveState
  /** The redemptions still to handle: the first ones, and how many in all. */
  unfulfilled: Loaded<{ items: RedemptionRecord[]; total: number }>
  recent: Loaded<{ items: RedemptionRecord[] }>
  checkinToday: Loaded<{ today: Schemas['CheckinToday'] }>
  sounds: Loaded<{ items: Schemas['Sound'][] }>
  playlists: Schemas['MusicPlaylist'][]
  feed: Loaded<{ items: FeedItem[] }>
  /** The mode in use. */
  mode: string
  credits: Loaded<{ credits: Schemas['Credits'] | null }>
  newViewers: Loaded<{ today: number; total: number }>
  /** The viewers tile's number is masked: the one in its line too. */
  viewersMasked?: boolean
  lists: HomeLists
  /** The session the stage shows (live, or the last one 下播後); none before the stream. */
  session?: Schemas['StreamSummary']
  stats: Line
  summary: Line
  mixer: Line
}

/** Every home tile's one-line summary, by tile ID. */
export function tileLines(d: TileData, t: T): Record<string, Line> {
  const { status, lastChat, lastAlert } = d.live
  // This session's count over the latest item, read with the session (every 30 s while live).
  const counted = (n: number | undefined, unit: string) => (n === undefined ? {} : { num: count(n), unit: t(unit) })
  // The stage blocks show their content on home itself; in edit mode they show only their name.
  const block: Line = { state: 'ready', text: '' }
  const next = d.unfulfilled.state === 'ready' ? d.unfulfilled.items[0] : undefined
  const waiting: Line | undefined =
    d.unfulfilled.state === 'ready' && d.unfulfilled.total
      ? {
          state: 'ready',
          num: count(d.unfulfilled.total),
          unit: t('home.units.fulfill'),
          text: next ? t('home.latest', { text: `${next.reward_title}（${next.user_name}）` }) : '',
        }
      : undefined
  return {
    pending: block,
    checklist: block,
    summary: d.summary,
    fulfill: waiting ?? (d.unfulfilled.state === 'ready' ? { state: 'ready', text: t('home.noUnfulfilled') } : { state: d.unfulfilled.state }),
    stats: d.stats,
    queue: queueLine(d.live.queues, t),
    chat:
      status === 'open'
        ? {
            state: 'ready',
            ...counted(d.session?.chatMessages, 'home.units.chat'),
            text: lastChat ? t('app.labelled', { label: lastChat.payload.userName, value: lastChat.payload.text }) : t('home.chatEmpty'),
          }
        : { state: status },
    alerts:
      status === 'open'
        ? { state: 'ready', ...counted(d.session?.alerts, 'home.units.alerts'), text: lastAlert ? alertLine(lastAlert.payload, t) : t('alerts.empty') }
        : { state: status },
    // What waits to be handled comes before what came last.
    redemption: waiting ?? recentLine(d.recent, t),
    checkin:
      d.checkinToday.state === 'ready' && d.checkinToday.today.full_today
        ? {
            ...(checkinLine(d.checkinToday, t) as Extract<Line, { state: 'ready' }>),
            text: t('appBar.tile.fullCards', { n: d.checkinToday.today.full_today, slots: d.checkinToday.today.recent[0]?.card_slots ?? 10 }),
          }
        : checkinLine(d.checkinToday, t),
    sound:
      d.sounds.state === 'ready'
        ? d.sounds.items.length
          ? {
              state: 'ready',
              num: count(d.sounds.items.length),
              unit: t('home.units.sound'),
              text: t('appBar.drawer.soundHint'),
            }
          : { state: 'ready', text: t('sound.empty') }
        : { state: d.sounds.state },
    scene:
      status !== 'open'
        ? { state: status }
        : d.live.obsState?.scene
          ? { state: 'ready', num: d.live.obsState.scene, text: t('appBar.tile.mode', { name: d.mode }) }
          : sceneLine(d.live.obsState, t),
    mixer: status === 'open' ? d.mixer : { state: status },
    bgm: status !== 'open' ? { state: status } : d.live.bgm ? bgmLine(d.live.bgm.payload, d.playlists, t) : { state: 'loading' },
    feed: d.feed.state === 'ready' ? feedTile(d.feed.items) : { state: d.feed.state },
    counter:
      status !== 'open'
        ? { state: status }
        : d.live.counters
          ? counterTile(d.live.counters)
          : { state: 'loading' },
    rehearsal: { state: 'ready', text: t('rehearsal.tile') },
    'image-sizes': { state: 'ready', text: t('imageSizes.tile') },
    'stream-info': { state: 'ready', text: t('streamInfo.tile') },
    rewards: rewardsLine(d.lists, t),
    polls: { state: 'ready', text: t('polls.tile') },
    commands: commandsLine(d.lists, t),
    songs: songsLine(d.lists, t),
    avatar: status === 'open' ? avatarLine(d.live, t) : { state: status },
    viewers:
      d.newViewers.state === 'ready'
        ? { state: 'ready', num: count(d.newViewers.total), unit: t('home.units.viewers'), text: t('viewers.newCount', { n: d.viewersMasked ? MASKED : count(d.newViewers.today) }) }
        : { state: d.newViewers.state },
    raids: { state: 'ready', text: t('raids.tile') },
    credits: creditsLine(d.credits, t),
    shoutouts:
      status === 'open' && d.live.clip
        ? {
            state: 'ready',
            ...(d.lists.shoutouts?.length ? { num: count(d.lists.shoutouts.length), unit: t('home.units.shoutouts') } : {}),
            text: t(`shoutouts.state.${d.live.clip.state}`),
          }
        : { state: status === 'open' ? 'loading' : status },
    'screen-tools':
      status !== 'open'
        ? { state: status }
        : d.live.breakCard
          ? withWarnings(breakLine(d.live.breakCard, t), d.live.warnings, t)
          : { state: 'loading' },
  }
}

/** A tile's (and its drawer's) name: its feature's, its module's, its block's, or its page's. */
export function tileName(id: string, t: T, te: (key: string) => boolean): string {
  const unbuilt = TILES.find((tile) => tile.id === id)?.unbuilt
  if (unbuilt) return t(unbuilt.label)
  // A stage block has its own name, even when a module shows it (還沒處理的兌換); so has 虛擬形象, whose page is 3D 形象.
  if (te(`home.blocks.${id}`)) return t(`home.blocks.${id}`)
  // A module's tile goes by its feature's name, as its page does (場景與模式, 休息卡片); the ID stays the module's.
  const module = TILES.find((tile) => tile.id === id)?.module ?? id
  const feature = FEATURES.find((f) => f.module === module)
  if (feature) return t(`features.${feature.id}.name`)
  if (te(`modules.names.${id}`)) return t(`modules.names.${id}`)
  // A tile that is no module's (e.g. 演練) is named after its page.
  const page = GROUPS.flatMap((g) => g.pages).find((p) => p.path === `/${id}`)
  return page ? t(page.label) : id
}
