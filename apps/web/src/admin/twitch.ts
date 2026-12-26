// Twitch values named in more than one place of the admin window.

/** The scopes (the Host refuses any that are not a feature's). */
export const SCOPES = {
  bannedUsers: 'moderator:manage:banned_users',
  chatMessages: 'moderator:manage:chat_messages',
  chatWrite: 'user:write:chat',
  follows: 'user:read:follows',
  raids: 'channel:manage:raids',
  redemptions: 'channel:manage:redemptions',
  shoutouts: 'moderator:manage:shoutouts',
} as const

/** What every sign-in asks for, whatever is ticked (`MVP_SCOPES` in crates/integrations). */
export const BASE_SCOPES = ['user:read:chat', 'moderator:read:followers', 'channel:read:subscriptions', 'channel:read:redemptions', 'bits:read'] as const

/** The redirect URL to register the Twitch app with. */
export const TWITCH_REDIRECT_URL = 'http://localhost'
