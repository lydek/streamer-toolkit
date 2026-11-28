// Example data for the song pages drawn ahead of their backend, as the prototype shows them. Each page imports this
// under a literal `if (import.meta.env.DEV)`, so a release build leaves it out.

/** YouTube 點播's queue: the one playing, one waiting and one over the length limit. */
export const musicRequests = [
  { title: 'Lemon - 米津玄師', viewer: '小魚', length: '4:15', playing: true, tooLong: false },
  { title: '夜に駆ける - YOASOBI', viewer: '莓莓', length: '4:21', playing: false, tooLong: false },
  { title: '很長的作業用 BGM 10 小時', viewer: '路人甲', length: '10:00:00', playing: false, tooLong: true },
]
/** The length limit the over-long request breaks, in minutes. */
export const maxMinutes = 6

/** 點歌規則: viewers who cannot request. */
export const blockedViewers = 2

/** 練唱台: connected, with the song being sung and its key. */
export const singingBooth = { address: '127.0.0.1:5173', song: '晴天', key: '+2' }
