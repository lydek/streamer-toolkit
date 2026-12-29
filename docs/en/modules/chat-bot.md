<!-- source: docs/modules/chat-bot.md source-sha256: c161f23b2aceb9471b87627466c3fcadadab10ea30bf6734692c324d3d34f263 -->
[繁體中文](../../modules/chat-bot.md) | **English**

# Chat bot

A complex module (see [architecture.md](../architecture.md) §3): the bot must never trigger itself, simulated events must never post, and posting past Twitch's limit makes Twitch ignore the streamer's account for 1 hour, so mistakes hurt viewers' trust directly. This file covers only rules and acceptance.

Module `bot` (the feature list's chat bot: the commands, other features' commands, timed messages, and thanks and greetings pages), off by default; turning it on first asks for `user:write:chat`.

## Posting
- Posts through Helix Send Chat Message (`user:write:chat`). With a bot account signed in, it speaks (`broadcaster_id` is the streamer, `sender_id` the bot, signed with the bot's token); with none set up, or while the bot needs signing in again, the streamer's own account does. Nothing is sent while the streamer is signed out. A mode's chat message takes the same path as the bot's own. Messages typed into the send box and the raid message always use the streamer's account. The Host implements the sending port; the module knows nothing of Helix.
- A message Twitch refuses from the bot account (`is_sent=false`, or 403 or 400) is not sent again as the streamer: the reason is logged and shown on the connections page, the chat commands page and among home's pending items, until a message goes out or the bot account is signed out. Chat restrictions (followers, subscribers, emotes, slow mode, account verification) and 403 come with "copy the /mod command". The reason is told apart by words in Twitch's code and message; one not recognised shows Twitch's own message.
- The bot account's chat messages (known by its Twitch user ID, also while it needs signing in again) are shown and logged as usual, and every other feature ignores them: they count for no command, song request, greeting, clip suggestion, check-in, counter, viewer list, first chat, timed message line or session message total, and it is on no leaderboard or credits list. The chat filter never deletes, times out or bans it. The chat log's "hide bots" covers it too. An ID that is the streamer's own is never left out.
- Command replies, timed messages, thanks and greetings, and song request replies all go into one local queue and are sent in order, rate-limited with the conservative value: at most 20 messages in any 30 seconds. Messages the streamer sends by hand from the send box are not queued or delayed, but count toward the same 30 seconds.
- The queue holds at most 20 messages; once it is full, new automatic messages are dropped. A message still waiting after 2 minutes is dropped too (e.g. a flood of follows during a raid), so no stale thanks go out. The number dropped goes to the log and shows in the running total since launch.
- Variables are replaced first, then leading and trailing blanks trimmed; a blank message is not sent, and one over 500 characters is cut to 500. Song request replies come filled in by the song requests module, and the bot sends them as they are without replacing variables again (a viewer's words are never read as variables).
- A failed send (Twitch refused it, did not send it with `is_sent=false`, or the rate limit is in effect) is not retried and goes to the log (without the message text). Signed out or without `user:write:chat`, nothing is sent or queued.
- Twitch's `message_id` of every message sent is kept for 5 minutes (at most 200). When chat brings a message with one of these IDs, the bot ignores it: it triggers no command (song requests included), does not count toward a timed message's chat lines, and triggers no greeting. The chat message may arrive before Twitch's answer: while a send from the streamer's account still waits for its answer, a message from that account with the same text as the one being sent is ignored too; a send from the bot account needs no such match (its messages are already left out by user ID). Messages the streamer types are handled as usual.
- Simulated events (`source=simulation`) and rehearsals never trigger a message and never reach the queue.
- With the module off, nothing is sent; messages still in the queue are dropped.

## Variables
Fixed replacements only, with no conditions or scripts. A variable it does not know stays as typed. Every variable has a Chinese and an English spelling with the same result, and they can be mixed:

| Chinese | English |
|---|---|
| `{觀眾}` | `{user}` |
| `{數量}` | `{amount}` |
| `{計數:名稱}` | `{count:name}` |
| `{直播時長}` | `{uptime}` |
| `{隨機:最小-最大}` | `{random:min-max}` |
| `{抽:甲\|乙\|丙}` | `{pick:a\|b\|c}` |
| `{參數}` | `{args}` |
| `{對象}` | `{target}` |
| `{追隨時間}` | `{followage}` |

- `{觀眾}`: the display name of the viewer who triggered it.
- `{數量}`: the bits, or the raid's viewers; other events have no such variable.
- `{計數:名稱}`: the current value of the counter named 名稱 (read through the counter module's public interface); without such a counter it stays as typed.
- `{直播時長}`: how long this stream has run (`H:MM`); 未開播 (not live) when there is no stream.
- `{隨機:最小-最大}`: a random number in the range, both ends included. The ends are non-negative whole numbers (up to the unsigned 64-bit limit), or numbers with a minus sign or a decimal point (up to 9 digits before the point and 6 after it); the number drawn shows as many decimals as the end with the most. With the minimum above the maximum, or written any other way, it stays as typed.
- `{抽:甲|乙|丙}`: one of the options separated by `|`, at random; options are trimmed and empty ones ignored, and with none left it stays as typed. No variables inside it.
- Only in command replies (other messages keep them as typed):
  - `{參數}`: the text after the command name; empty when there is none.
  - `{對象}`: the first word of the arguments without a leading `@`; the viewer themself when there is no such word.
  - `{追隨時間}`: how long the viewer who typed the command has followed (Helix Get Channel Followers, base scope `moderator:read:followers`), in the two largest units (「1 年 3 個月」, 「2 個月 5 天」, 「12 天」, 「不到 1 天」, by the UTC calendar); 未追隨 (not following, the streamer included) without a follow, 查不到 (unknown) when it cannot be asked. Asked when the message's turn comes, once per message.
- Replacement is a single pass: a viewer's words are never read as variables. When `{參數}` or `{對象}` is used and the template (without leading blanks) does not itself start with `!`, `/` or `.`, every such character and blank at the start of the result is removed (a viewer cannot make the streamer's account type a command); if nothing is left, nothing is sent.
- The buttons under a reply field show the Chinese name and insert the Chinese spelling at the caret (as the default messages are written); `{隨機}` and `{抽}` then have their sample part selected, and `{計數}` opens a searchable list of counters and inserts the picked name. Each place lists only what it can use: commands `{user}` `{args}` `{target}` `{followage}` `{random:}` `{pick:}` `{count:}` `{uptime}`; timed messages `{random:}` `{pick:}` `{count:}` `{uptime}`; thanks and greetings have one row, `{user}` `{amount}`, inserting into the field focused last (`{amount}` is enabled only for bits and raids). Command replies, timed messages and song request replies draw variables as blocks, marking one that will not be replaced with red and a wavy underline. The commands page and dialog have a help panel for the variables. A field that is full, or too full for the variable, says that the limit is reached.

## Trying a message, and "will not be replaced"
- The command and timed-message dialogs have a try button (commands take a sample viewer and arguments), and each thank-you and greeting message has a ▶ (the result shows as a toast). The Host fills the message in with the same replacement as the chat: counter values and stream length are the current ones, `{followage}` is the fixed sample "1 年 3 個月" (Twitch is not asked), `{amount}` is 50, 300 and 1500 for the three bit tiers and 8 for a raid.
- Under the reply field, "will not be replaced: …" lists live what stays as typed: a misspelled name, one not available there, an invalid range, a number outside the limits above, a counter that does not exist. It only warns and never blocks saving; text with no closing `}` is not a variable.
- Neither one sends to chat, enters the queue, takes a cooldown or rate slot, or writes anything; both work with the module off or signed out.

## Commands
- A command: name, reply, who may use it, cooldown and per-viewer cooldown (each 0–3600 seconds, 0 for none) and enabled. At most 100. A command has 1–100 replies of up to 500 characters each, and each use posts one of them at random.
- Names share the one command table of every feature (`chat_commands` in `settings.json`): the same naming rules, a name belongs to only one feature (`commands.taken` otherwise), and the same matching tells whether a viewer typed a command.
- The other features' commands page (`/commands-other`) lists them read-only (check-in, song requests, shoutouts, counters; only what the command table holds): name, feature, who may use it, with a link where it can be changed (check-in, counters; the song request command has no setting screen yet); shoutouts are marked as having fixed names. A new or renamed command that clashes says who has the name under the field (with a link where it can be changed) and cannot be saved.
- Who may use it follows the four shared levels (everyone, subscriber, VIP, moderator), each also letting in the levels above it; the streamer may always use it.
- Cooldowns: per command, two kinds. The cooldown is shared by everyone and counts from the last reply; the per-viewer cooldown counts for each Twitch user ID from the last reply to that viewer. While a reply still waits in the queue, they have not passed either. A reply needs both to have passed; a command stopped by either gets no reply and no notice, and restarts neither. Both apply to the streamer too. Kept in memory only, cleared on restart.
- A disabled command does not reply, but keeps its name, so no other feature can take it.
- Text after the command (arguments) does not affect the triggering; only `{參數}` and `{對象}` use it.
- Replies are posted as the streamer, so a reply containing a command name shows in chat, but by the posting rules it never triggers a command again.

## Timed messages
- One: name, message, every how many minutes (5–120), at least how many chat lines in between (0–100) and enabled. At most 20.
- Timed only while live (by the stream status): the first interval counts from the stream's start; at the end of a stream the timer stops, and the next stream starts it again from its start.
- When one is due, the chat lines since its last send (or since the stream started, if not sent yet this stream) are counted; with fewer than set, this time is skipped until the next interval, with nothing saved up to send later. The count leaves out the bot's own messages and simulated events.
- Several due at once go into the queue in order.
- The list shows each one's next time; 未開播 (not live) when there is no stream.

## Thanks and greetings
- Each row can be switched and its message changed: new followers, first chat, return visits, subs and resubs, bits in three tiers (1–99, 100–999, 1000 and more), and raids.
- Each Twitch event is thanked at most once: the same event received again sends nothing (by its event ID).
- Subs and resubs leave out gifts: Twitch sends a separate sub event for every gifted sub (`is_gift=true`), and these are not thanked, as with alerts, or one gift of 20 would fill the queue. The gift itself (`channel.subscription.gift`) has no row in the prototype and is not thanked in this phase.
- The streamer's own messages trigger neither first chat nor return visits.
- First chat uses the existing judgement (Twitch's first-chat mark, or the toolkit seeing the viewer for the first time when the mark cannot be read); the mark may arrive before or after its message; the greeting waits for both, once per message. A first chat is not a return visit.
- Return visits:
  - Triggered when a returning viewer chats for the first time this stream and their last-seen time before this message is longer ago than the set days (1–365, 7 by default). The viewer directory reports the last-seen time before updating it, rather than writing first and reading back.
  - At most once per viewer per stream; kept in memory and started again with each new stream. Nothing triggers when there is no stream.
  - Two ways: 只提示我 (only tell me) tags that chat line in the chat log and the docked chat with 回訪 · N 天沒來 (back after N days) and sends nothing; 發訊息 (post) sends the set message.
- Thanks and greetings are sent when not live too (except return visits).
- The prototype's 你已經來了 {次數} 次 (you have been here N times) needs a count of the streams each viewer came to, which this phase does not keep, so `{次數}` is not offered.

## Data
- Commands (except their names and who may use them, which live in the command table), timed messages, and thanks and greetings are kept in `settings.json`; no table of its own, and no viewer data of its own.
- Which viewers this stream already got a return-visit greeting, and the kept `message_id`s, live in memory only and are cleared on restart.

## Acceptance
- A tried reply uses the same replacement as the real one, is not sent, takes no cooldown and writes no record; `{觀衆}` and a `{random:}` over the 64-bit limit are listed as not replaced.
- Commands, variables, who may use them and cooldowns work as set; a disabled command does not reply; a command name never clashes with another feature's; every other feature's command is listed and cannot be edited there, and a clash cannot be saved.
- A viewer's words are never read as variables, and cannot make the streamer's account post a message starting with `!`, `/` or `.`.
- Messages the bot sends never trigger a command, count toward a timed message's chat lines or trigger a greeting (even with a trigger word in them), also when the chat message arrives before Twitch's answer; commands the streamer types get replies as usual.
- Simulated events and rehearsals send nothing; nothing is sent with the module off, with the streamer signed out, or when no account has the scope.
- With a bot account it speaks; while it needs signing in again the streamer's account does. A refused message is not sent again from another account, and the reason shows until one goes out.
- The bot account's messages are only shown and logged: they trigger no feature and count in no statistic.
- Once 20 messages have gone out in any 30 seconds (messages sent by hand included), the bot waits until there is room again before sending its messages; messages sent by hand are never held back. Messages are dropped and logged when the queue is full or they have waited too long.
- Timed messages are sent only while live, at the set interval and chat-line minimum, skipped when chat was too quiet; none after the stream ends.
- Each kind of thanks and greeting is sent as set; the same event only once; bits pick the message by tier; sub events from gifts are not thanked; the streamer triggers neither first chat nor return visits.
- Return-visit days are counted from the last-seen time before this message; a second message in the same stream does not trigger it again; 只提示我 only tags and sends nothing.
- All of the above have tests (sending through a fake port, time from a controllable clock).
