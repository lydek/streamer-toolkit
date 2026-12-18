import { i18n } from '../i18n'
import type { Schemas } from './api'
import type { TableSort } from './tableSort'

type Song = Schemas['SongView']
export type SongSort = TableSort<'title' | 'artist' | 'category' | 'last_sung' | 'requested'>

/** A sorted copy of the song list. Songs with the same value keep the order they came in. */
export function sortSongs<S extends Song>(songs: readonly S[], sort: SongSort, categoryName: (id: string | null) => string): S[] {
  const collator = new Intl.Collator(i18n.global.locale.value, { sensitivity: 'base' })
  const compare: Record<SongSort['by'], (a: S, b: S) => number> = {
    title: (a, b) => collator.compare(a.title, b.title),
    artist: (a, b) => collator.compare(a.artist, b.artist),
    category: (a, b) => collator.compare(categoryName(a.category_id), categoryName(b.category_id)),
    // Never sung counts as the oldest.
    last_sung: (a, b) => (a.last_sung_at ? Date.parse(a.last_sung_at) : 0) - (b.last_sung_at ? Date.parse(b.last_sung_at) : 0),
    requested: (a, b) => a.request_count - b.request_count,
  }
  const by = compare[sort.by]
  const sign = sort.order === 'asc' ? 1 : -1
  return [...songs].sort((a, b) => sign * by(a, b))
}
