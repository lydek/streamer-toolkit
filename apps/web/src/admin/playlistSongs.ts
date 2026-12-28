import { nextTick, type ShallowRef } from 'vue'
import { type Schemas, api, client } from './api'

type Playlist = Schemas['MusicPlaylist']

/**
 * Saves which songs the playlists have: `songs`, what `edit` makes of one playlist's; `playlists`, the ones a track is in.
 * One change after another, whichever of the two it is, each from what the one before left: a playlist is saved whole, so
 * two at once would undo each other. It is the page's and not the open row's: changes still waiting go on after the row is
 * closed. A refused one is said, the list read again, and false comes back.
 */
export function playlistSaver(library: ShallowRef<Schemas['MusicLibrary'] | undefined>, load: () => Promise<unknown>, report: (e: unknown) => unknown) {
  let last: Promise<unknown> = Promise.resolve()
  /** `write` sends the change, and gives what it makes of each playlist. */
  const inTurn = (write: (now: Playlist[]) => Promise<(p: Playlist) => string[]> | undefined) => {
    const done = last.then(async () => {
      const sent = write(library.value?.playlists ?? [])
      if (!sent) return false
      let ok = true
      try {
        const songsOf = await sent
        // Kept here too: when the list cannot be read again, the next change must not bring an old one back.
        const kept = library.value!
        library.value = { ...kept, playlists: kept.playlists.map((p) => ({ ...p, tracks: songsOf(p) })) }
      } catch (e) {
        ok = false
        report(e)
      }
      await load()
      // The new list reaches the rows on the next render.
      await nextTick()
      return ok
    })
    last = done.catch(() => {})
    return done
  }
  return {
    songs: (id: string, edit: (ids: string[]) => string[]) =>
      inTurn((now) => {
        const playlist = now.find((p) => p.id === id)
        // Deleted meanwhile.
        if (!playlist) return
        const tracks = edit(playlist.tracks)
        return api(client.PUT('/api/admin/music/playlists/{id}/tracks', { params: { path: { id } }, body: { tracks } })).then(
          () => (p) => (p.id === id ? tracks : p.tracks),
        )
      }),
    playlists: (track: string, ids: string[]) =>
      inTurn(() =>
        api(client.PUT('/api/admin/music/{id}/playlists', { params: { path: { id: track } }, body: { playlists: ids } })).then(() => (p) => {
          if (!ids.includes(p.id)) return p.tracks.filter((s) => s !== track)
          return p.tracks.includes(track) ? p.tracks : [...p.tracks, track]
        }),
      ),
  }
}
