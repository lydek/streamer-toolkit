<!-- source: docs/modules/chat-filter.md source-sha256: 7d6faca1b853ca85012f965376dc2d721e57404879f5f6a27b828fc36b2dbeca -->
[繁體中文](../../modules/chat-filter.md) | **English**

# Chat filter

A complex module (see [architecture.md](../architecture.md) §3). This document covers only rules and acceptance.

Module ID `chat-filter`, off by default; turning it on asks for `moderator:manage:chat_messages` and `moderator:manage:banned_users`. Settings live in `chat_filter` in `settings.json`, read and written whole through `GET`/`PUT /api/admin/chat-filter`. Each of the six rules has its own switch, all off by default.

## Rules
| Rule | Broken when | Default / minimum |
|---|---|---|
| Blocked terms | the message holds a term from the list | — |
| Links | an address is not among the allowed ones | — |
| Repeats | a viewer sends the same sentence for the Nth time within X seconds | 30 s, 3 times / 1 s, 2 times |
| Too many emotes | **more than** N Twitch emotes | 15 / 1 |
| All caps | at least N English letters, every one upper case | 10 / 5 |
| Same character | one character (either case) N times or more in a row, spaces not counted | 12 / 3 |

- Blocked terms, links, all caps and same character look only at what the viewer typed: Twitch emotes and @mentions are left out. Extension emotes (BTTV, 7TV) are plain text.
- Before comparing, invisible characters (zero-width, direction marks and the like) are removed and full-width letters and digits become ASCII.

### Blocked terms
- Case-insensitive; runs of spaces count as one.
- Where a term starts or ends with an English letter or digit, that side needs a word boundary (anything else is one, so `這是spoil啦` matches `spoil`); other scripts match anywhere in the message.
- `*` stands for any characters of one word: `*spoil*` matches part of a word. A term of only `*` can't be added; a term is at most 100 characters.

### Links
- Anything starting with `http://`, `https://` or `www.`, or a bare `abc.com` with a common top-level domain (`.com`, `.net`, `.gg`, `.tv`, `.tw`, ...). `3.5` and `hi.how` are not links. Without `http://`, a domain that follows a colon or a slash counts too (`dc:discord.gg/abc`, `yt/abc.com`), but file names do not: the last part of a Windows path (`C:/…`, `C:\…`; the first part always counts), and a last part after a slash that ends in `.ai` (`art/logo.ai`), unless that part is followed by a slash or, apart from punctuation at its end, contains `:`, `?`, `#`, `=` or `..` (`C:/a/evil.com/`, `C:/a/evil.com?x=1`); a domain in the path of something that already is a link does not count separately. Without `http://`, a domain whose ending runs straight into a symbol such as `=`, `!`, `@`, `-` or `_` counts too (`abc.com=1`, `abc.com-1`, `abc.com@hi`; so does the part of an email address before the `@` when it looks like a domain); what follows that way is not its path, so a domain further on is still checked (`youtube.com=1/evil.com`).
- The host actually visited decides: `https://youtube.com@evil.com`, `youtube.com.evil.com` and `notyoutube.com` are not covered by an allowed `youtube.com`. Neither is a host with characters no domain can have, or with consecutive dots, in front (`https://evil.com=.youtube.com`, `https://evil.com..youtube.com`).
- An allowed address is kept as a domain (without `http://`, `www.` or a path) and covers its subdomains.

### Editing the lists
- Several entries can be pasted at once, saved in one write: blocked terms one per line, allowed addresses separated by spaces, line breaks or commas. Entries of a wrong form are left out and named, and ones already listed are not added again.
- Several entries can be ticked and deleted together, also in one write: when it fails none is deleted and the ticks stay.

### Repeats
- Compared after trimming and removing invisible characters, English case-insensitive.
- Kept in memory only, at most 1000 messages; in a very fast chat a long window forgets its oldest ones.

## Who is never affected
- The broadcaster and moderators (including the lead moderator badge) are never affected.
- "Never affected › Edit" ticks VIPs, subscribers (founders included) and each custom viewer group; VIPs and subscribers are ticked by default. Kept in `chat_filter.exempt`.
- VIPs and subscribers are judged by **the badges of that message**, never by the roles synced into the viewer list (they may be out of date).
- Groups are looked up only when a message breaks a rule and a group is ticked (through the viewers module's public query, uncached). "Show in chat" and the "custom groups" and "viewer list" switches don't matter; a deleted group exempts nobody. If the query fails, the message is left alone.
- Account IDs the Host lists (the streamer and the chat bot account) are never affected. While the bot account is signed in or needs signing in again, the list shows it like the streamer, and it cannot be unticked; with none set up, or after signing out, it is not listed.
- Single accounts can't be exempted; use a group.
- The Twitch AutoMod row only opens the settings page of the Twitch dashboard (in the browser, the address built from the signed-in login); this tool neither reads nor changes AutoMod.

## What is done
- Each rule picks delete message, timeout or ban. Repeats default to a 1-minute timeout and same character to a 30-second one; the others delete.
- A timeout is 1 second to 14 days (Twitch's limit): the page changes a longer one to 14 days and says so, and the Host takes only 1 to 1209600 seconds.
- A message that breaks several rules gets only the heaviest: ban over timeout over delete, the longer of two timeouts; the record names that rule.

## Actions
- Only Twitch messages of your own channel: simulated and rehearsal messages and other channels' Shared Chat messages are left alone. It filters even while the chat feature is off.
- One worker calls Helix (`DELETE moderation/chat` to delete, `POST moderation/bans` to time out or ban), one at a time and at most about 300 a minute, leaving the rest of the rate limit to redemptions, songs and the chat bot. Timeouts and bans have a queue of their own, served before deletes; each holds 200, and when full, new ones are dropped and counted in the log.
- Queuing a timeout or ban drops that viewer's waiting deletes (Twitch clears them with it). While one is queued or in flight, and for 10 seconds after it succeeds (or until a shorter timeout ends), nothing more is done about that viewer's later messages.
- On 429 the same message is sent again after the reset; other refusals are not retried. Nothing is called without the permission, and nothing is sent if the feature was switched off while queued.
- A message may show briefly before it goes and may still trigger a chat command. Nothing is processed while the program is closed or not connected to Twitch, and nothing is caught up later.

## Record and lifting
- The record has its own page (過濾紀錄, `/admin/chat-filter-log`); the rules page shows under its title how many were handled today, and that line opens it.
- Every action (failed ones too: no permission, or refused by Twitch) is a row in `chat_filter_actions`: time, viewer, message, rule, action. Only real chat is recorded; rows are kept as long as chat records.
- `GET /api/admin/chat-filter/actions?since=` answers the latest 100 and how many succeeded from `since` on (the admin window sends the start of its local day). A failed write is retried after 1, 2 and 4 seconds; if it still fails, it is logged, and the number of records lost this way since the app started is returned as `failed_writes`, which the record page shows as a notice. When the record changes, `chat_filter.changed` is published to the admin window only.
- A timeout or ban row can be lifted (`POST /api/admin/chat-filter/actions/{id}/undo`); deletes and failed rows can't. Only what that row placed is lifted: Get Banned Users is read first, and Unban is called only when the creation and end times match (to the second); a later timeout or ban (also one made on Twitch) answers 409; nothing in place (expired, or lifted on Twitch) counts as done.
- Known limit: Twitch's Unban User can't say which one to lift, so a timeout or ban placed between the read and the unban is lifted too.
- The remote console has no routes for lifting or for the filter's settings.
