import { expect, it } from 'vitest'
import music, { snapshot } from './fake'
import { isPlaylistOnly, videoOf } from './youtube'

it('takes the video from YouTube and YouTube Music links', () => {
  expect(videoOf('https://www.youtube.com/watch?v=jfKfPfyJRdk')).toBe('jfKfPfyJRdk')
  expect(videoOf('https://music.youtube.com/watch?v=jfKfPfyJRdk&list=RDAMVM1')).toBe('jfKfPfyJRdk')
  expect(videoOf(' https://youtu.be/jfKfPfyJRdk?t=30 ')).toBe('jfKfPfyJRdk')
  expect(videoOf('https://m.youtube.com/watch?v=jfKfPfyJRdk')).toBe('jfKfPfyJRdk')
  for (const path of ['live/jfKfPfyJRdk?si=x', 'shorts/jfKfPfyJRdk', 'embed/jfKfPfyJRdk'])
    expect(videoOf(`https://youtube.com/${path}`)).toBe('jfKfPfyJRdk')
  expect(videoOf('www.youtube.com/watch?v=jfKfPfyJRdk')).toBe('jfKfPfyJRdk')
  expect(videoOf('youtu.be/jfKfPfyJRdk')).toBe('jfKfPfyJRdk')
  expect(videoOf('https://youtu.be/jfKfPfyJRdk/')).toBe('jfKfPfyJRdk')
})

it('refuses links that are not a single YouTube video', () => {
  expect(videoOf('https://www.youtube.com/playlist?list=PL123')).toBeUndefined()
  expect(videoOf('https://youtube.com.evil.example/watch?v=jfKfPfyJRdk')).toBeUndefined()
  expect(videoOf('javascript:alert(1)')).toBeUndefined()
  expect(videoOf('https://www.youtube.com/watch?v=short')).toBeUndefined()
  expect(videoOf('not a link')).toBeUndefined()
  expect(videoOf('https://www.youtube.com/embed/videoseries?list=PL123')).toBeUndefined()
  expect(isPlaylistOnly('https://www.youtube.com/playlist?list=PL123')).toBe(true)
  expect(isPlaylistOnly('https://www.youtube.com/watch?v=jfKfPfyJRdk&list=PL123')).toBe(false)
  expect(isPlaylistOnly('https://example.com/?list=abc')).toBe(false)
})

it('never plays a video YouTube refuses, and goes on with the next track when the one playing is deleted', () => {
  const playing = () => snapshot()['bgm.player'][0]!.payload.track?.id
  const control = (action: 'next' | 'previous') => music['/api/admin/music/player'].post('', { action })
  expect(playing()).toBe('y1')
  for (const id of ['t1', 't3', 't5']) {
    control('next')
    expect(playing()).toBe(id)
  }
  control('previous')
  expect(playing()).toBe('t3')
  music['/api/admin/music/{id}'].delete('y1')
  expect(playing()).toBe('t3')
  music['/api/admin/music/{id}'].delete('t3')
  expect(playing()).toBe('t5')
})

it('stays stopped when YouTube refuses every track of the playlist, however often play is pressed', () => {
  const list = music['/api/admin/music/playlists'].post('', { name: '只有擋掉的' }) as { id: string }
  music['/api/admin/music/{id}/playlists'].put('y2', { playlists: [list.id] })
  const state = () => snapshot()['bgm.player'][0]!.payload.state
  music['/api/admin/music/player'].post('', { action: 'play', playlist: list.id })
  expect(state()).toBe('stopped')
  music['/api/admin/music/player'].post('', { action: 'play' })
  expect(state()).toBe('stopped')
})
