// What the old prototype shows and the contract does not carry yet: the fake fills it in, the pages read it.
import type { components } from '../../../src/api/schema'

type Schemas = components['schemas']

export type Request = Schemas['RequestView'] & {
  /** The channel points the request cost. */
  cost?: number
  /** When the song now being sung started. */
  started_at?: string
  /** The character the old file puts on the requester's avatar. */
  viewer_initial?: string
  last_sung_at?: string | null
  /** Minutes until this queued song starts. */
  eta_min?: number
  viewer_color?: string
}

export type Board = Omit<Schemas['RequestBoard'], 'singing' | 'queued'> & {
  singing: Request | null
  queued: Request[]
  today?: { sung: number; byViewers: number }
}

export type Song = Schemas['SongView'] & { booth?: Schemas['BoothState']; cooling_down?: boolean }

export type Found = Schemas['FoundLink'] & { videos?: Schemas['FoundVideo'][] }

export type Library = Schemas['SongLibrary'] & {
  songs: Song[]
  /** Songs past the ones listed; searching reaches them too. */
  more?: Song[]
  total?: number
  linked?: number
  /** Search results still waiting for the streamer. */
  found?: Found[]
}
