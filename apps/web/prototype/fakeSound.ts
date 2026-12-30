const RATE = 22_050

/**
 * Stands in for the Host's file at `path`. The prototype has none, so a library sound is three notes of its own, always
 * the same for one path, and a music track is a second of silence. 16-bit mono WAV.
 */
export function fakeSound(path: string) {
  const bytes = new Uint8Array(44 + RATE * 2)
  const view = new DataView(bytes.buffer)
  const text = (at: number, s: string) => [...s].forEach((c, i) => view.setUint8(at + i, c.charCodeAt(0)))
  text(0, 'RIFF')
  view.setUint32(4, 36 + RATE * 2, true)
  text(8, 'WAVEfmt ')
  view.setUint32(16, 16, true)
  view.setUint16(20, 1, true)
  view.setUint16(22, 1, true)
  view.setUint32(24, RATE, true)
  view.setUint32(28, RATE * 2, true)
  view.setUint16(32, 2, true)
  view.setUint16(34, 16, true)
  text(36, 'data')
  view.setUint32(40, RATE * 2, true)
  if (!path.startsWith('/sounds/')) return bytes
  const seed = [...path].reduce((n, c) => (n * 31 + c.charCodeAt(0)) >>> 0, 7)
  for (let i = 0; i < RATE; i++) {
    const at = i / RATE
    let wave = 0
    for (let note = 0; note < 3; note++) {
      const since = at - note * 0.14
      if (since < 0) continue
      // A step of the major pentatonic scale from C5, so any three sound well together.
      const step = Math.floor(seed / 10 ** note) % 10
      const semitones = [0, 2, 4, 7, 9][step % 5]! + (step > 4 ? 12 : 0)
      wave += Math.sin(2 * Math.PI * 523.25 * 2 ** (semitones / 12) * since) * Math.min(since * 200, 1) * Math.exp(-7 * since)
    }
    view.setInt16(44 + i * 2, wave * 0.15 * 32_767, true)
  }
  return bytes
}
