// `/overlay/clip/`: shows the current SO clip through Twitch's official embed. Read-only: the Host decides what
// plays and when; this page only follows `clip.state`, from the snapshot after every (re)connect.
import { i18n } from '../i18n'
import type { Incoming } from '../chat/chat'
import { connectOverlaySocket } from '../socket'
import { type ClipState, render, view } from './clip'

const root = document.getElementById('clip')!
const notice = i18n.global.t('overlay.clip.tooSmall')
let state: ClipState | null = null
let lastSeq = 0

const show = () => render(root, view(state, { width: innerWidth, height: innerHeight }, location.hostname), notice)

addEventListener('resize', show)
connectOverlaySocket<Incoming>('clip', (msg) => {
  if (msg.type === 'snapshot') {
    lastSeq = msg.seq
    state = msg.payload['clip.state'][0]?.payload ?? null
  } else if (msg.type === 'clip.state' && msg.seq > lastSeq) {
    lastSeq = msg.seq
    state = msg.payload
  } else return
  show()
})
