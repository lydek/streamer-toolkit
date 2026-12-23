// The live events each overlay page with a preview reads (`OverlayKind::reads` in the Host; the test compares them). The
// admin stream also carries the Client ID, the paired devices and more, which no preview needs. `screen.media` is left
// out: a preview plays none.
export const OVERLAY_READS: Record<'chat' | 'alerts' | 'checkin', readonly string[]> = {
  chat: ['chat.message', 'chat.removed', 'template.changed', 'screen.appearance'],
  alerts: ['alert', 'template.changed', 'presentation.stopped', 'presentation.skipped', 'screen.appearance'],
  checkin: ['checkin.stamped', 'checkin.hidden', 'presentation.stopped', 'presentation.skipped', 'screen.appearance'],
}
