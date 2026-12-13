<!-- source: docs/modules/chat-filter.md source-sha256: 980799ebbca4ee61d23fbcb31c6fc984802c1a307a78d3e2cc64b17bf3a0ca27 -->
[繁體中文](../../modules/chat-filter.md) | **English**

# Chat filter

A complex module (see [architecture.md](../architecture.md) §3). This document covers only rules and acceptance.

Module ID `chat-filter`, off by default; turning it on asks for `moderator:manage:chat_messages`. Settings live in `chat_filter` in `settings.json`, read and written whole through `GET`/`PUT /api/admin/chat-filter`. Each of the six rules has its own switch, all off by default. For now the only action is deleting the message.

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
- Anything starting with `http://`, `https://` or `www.`, or a bare `abc.com` with a common top-level domain (`.com`, `.net`, `.gg`, `.tv`, `.tw`, ...). `3.5` and `hi.how` are not links.
- The host actually visited decides: `https://youtube.com@evil.com`, `youtube.com.evil.com` and `notyoutube.com` are not covered by an allowed `youtube.com`.
- An allowed address is kept as a domain (without `http://`, `www.` or a path) and covers its subdomains.

### Repeats
- Compared after trimming and removing invisible characters, English case-insensitive.
- Kept in memory only, at most 1000 messages; in a very fast chat a long window forgets its oldest ones.

## Who is never affected
- The broadcaster, moderators (including the lead moderator badge), VIPs and subscribers (founders included), judged by **the badges of that message**, never by the roles synced into the viewer list (they may be out of date).
- Account IDs the Host lists (only the broadcaster for now; the chat bot account joins in phase 9).

## Actions
- Only Twitch messages of your own channel: simulated and rehearsal messages and other channels' Shared Chat messages are left alone. It filters even while the chat feature is off.
- One worker queue calls Helix `DELETE moderation/chat`, one at a time and at most about 300 a minute, leaving the rest of the rate limit to redemptions, songs and the chat bot. The queue holds 200; when full, new ones are dropped and counted in the log.
- On 429 the same message is sent again after the reset; other refusals are not retried. Nothing is called without the permission, and nothing is sent if the feature was switched off while queued.
- A message may show briefly before it goes and may still trigger a chat command. Nothing is processed while the program is closed or not connected to Twitch, and nothing is caught up later.
