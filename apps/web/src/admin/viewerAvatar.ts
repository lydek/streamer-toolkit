/** The first character of a name for its avatar circle (one emoji or CJK character counts as one). */
export const firstChar = (name: string) => (Array.from(name.trim())[0] ?? '').toUpperCase()

// Only colours in these forms reach a style: the colour comes from chat, so nothing else may get into the CSS.
const HEX = /^#[0-9a-f]{6}$/i
const RGB = /^rgb\(\s*\d{1,3}\s*,\s*\d{1,3}\s*,\s*\d{1,3}\s*\)$/i

/**
 * The avatar circle's background for a viewer's name colour: darkened (35% of the colour over the dark surface) so
 * light text keeps at least 4.5:1 even on Twitch's brightest name colours; none for a missing or odd colour.
 */
export function avatarTint(color: string | undefined): string | undefined {
  if (!color || !(HEX.test(color) || RGB.test(color))) return undefined
  return `color-mix(in srgb, ${color} 35%, var(--p-surface-800))`
}

// Twitch emote IDs are letters, digits, `_` and `-` (for example `25` or `emotesv2_…`).
const EMOTE_ID = /^[A-Za-z0-9_-]+$/

/** The image of a Twitch emote on Twitch's CDN, or none for an ID that is not a plain emote ID. */
export function emoteUrl(id: string | undefined): string | undefined {
  return id && EMOTE_ID.test(id) ? `https://static-cdn.jtvnw.net/emoticons/v2/${id}/default/dark/1.0` : undefined
}
