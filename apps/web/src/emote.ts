/** Twitch's image CDN, the only other host pages load images from. */
export const TWITCH_CDN_HOST = 'static-cdn.jtvnw.net'

// Twitch emote IDs are letters, digits, `_` and `-` (for example `25` or `emotesv2_…`).
const EMOTE_ID = /^[A-Za-z0-9_-]+$/

/** The image of a Twitch emote on Twitch's CDN, or none for an ID that is not a plain emote ID. */
export function emoteUrl(id: string | undefined, scale: '1.0' | '3.0' = '1.0'): string | undefined {
  return id && EMOTE_ID.test(id) ? `https://${TWITCH_CDN_HOST}/emoticons/v2/${id}/default/dark/${scale}` : undefined
}
