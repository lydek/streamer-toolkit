// What is bound to each reward, for the reward drawer. Prototype only: the Host has no such list yet (#1097 is screens
// first), so it is read from what the pages already know, plus two samples for the kinds that have no page yet, and
// every change stays in memory.
import { reactive } from 'vue'

export type Kind = 'sound' | 'soundCombo' | 'media' | 'avatar' | 'checkin' | 'song' | 'counter'

export interface Binding {
  id: string
  kind: Kind
  enabled: boolean
  /** The chosen sound, clip, interaction, counter, combo; `request` or `random` for 點歌. */
  value?: string
}

export interface Choice {
  value: string
  label: string
}

export interface KindInfo {
  icon: string
  /** The page that holds the rest of this action's settings. */
  page: string
}

export const KINDS: Record<Kind, KindInfo> = {
  sound: { icon: 'pi pi-volume-up', page: '/sounds' },
  soundCombo: { icon: 'pi pi-sliders-h', page: '/sounds' },
  media: { icon: 'pi pi-video', page: '/media' },
  avatar: { icon: 'pi pi-user', page: '/avatar' },
  checkin: { icon: 'pi pi-check-square', page: '/checkin' },
  song: { icon: 'pi pi-microphone', page: '/song-rules' },
  counter: { icon: 'pi pi-hashtag', page: '/counters' },
}
export const KIND_ORDER = Object.keys(KINDS) as Kind[]

/** The kinds that are one fixed action: nothing to choose, the page has the rest. */
export const FIXED: Kind[] = ['checkin']

/** Sample sound combos until the combo feature has a list to read. */
export const SAMPLE_COMBOS: Choice[] = [
  { value: 'combo-cat', label: '貓咪合奏' },
  { value: 'combo-cheer', label: '歡呼三連' },
]

/** Sample actions for the kinds no page lists yet (the combo feature, a counter bound to a reward). */
export const SAMPLES: Record<string, Binding[]> = {
  'r-cat': [{ id: 'r-cat:soundCombo', kind: 'soundCombo', enabled: true, value: 'combo-cat' }],
  'r-water': [{ id: 'r-water:counter', kind: 'counter', enabled: false, value: 'c1' }],
}

export type Catalog = Record<Kind, Choice[]>

/**
 * `seeds(rewardId)` is what the rest of the app already says is bound; the edits (switch, choice, removal, an added
 * action) are kept here on top of it.
 */
export function useBindings(seeds: (rewardId: string) => Binding[]) {
  const edits = reactive<Record<string, Partial<Binding>>>({})
  const removed = reactive(new Set<string>())
  const added = reactive<Record<string, Binding[]>>({})
  let serial = 0

  const of = (rewardId: string) =>
    [...seeds(rewardId), ...(added[rewardId] ?? [])].filter((b) => !removed.has(b.id)).map((b) => ({ ...b, ...edits[b.id] }))

  return {
    of,
    count: (rewardId: string) => of(rewardId).length,
    set: (id: string, patch: Partial<Binding>) => void (edits[id] = { ...edits[id], ...patch }),
    remove: (id: string) => void removed.add(id),
    add(rewardId: string, kind: Kind, value?: string) {
      const binding: Binding = { id: `${rewardId}:${kind}:new${serial++}`, kind, enabled: true, value }
      added[rewardId] = [...(added[rewardId] ?? []), binding]
      return binding
    },
  }
}

export type Bindings = ReturnType<typeof useBindings>

/** The kinds a reward can still take: each once, except the ones that can repeat. */
const REPEATABLE: Kind[] = ['avatar', 'counter']
export const freeKinds = (bound: Binding[]) => KIND_ORDER.filter((k) => REPEATABLE.includes(k) || !bound.some((b) => b.kind === k))
