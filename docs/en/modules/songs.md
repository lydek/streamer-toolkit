<!-- source: docs/modules/songs.md source-sha256: 685b650f64215ab36169fd58becc43ee980a4a49a544501716ea80be86fa8546 -->
[繁體中文](../../modules/songs.md) | **English**

# Song requests

A complex module (see [architecture.md](../architecture.md) §3): a song is stored only once, requests have illegal state transitions, the rules (per-viewer limits, the same song's cooldown) must hold the same way for every way of requesting, and songs requested with channel points involve refunds, so mistakes hurt viewers' trust directly. This file covers only rules, state transitions and acceptance.

Module `songs` (the feature list's song requests: the requests, song list and request rules pages), on by default (it needs no Twitch scope).

## Song list
- A song: title (1–100 characters), artist (optional, up to 100), category (optional; none is "uncategorised"), YouTube link (optional; only `youtube.com/watch?v=` and `youtu.be/` addresses), when it was last sung, and how many times it was requested.
- The same song means the same title and artist once normalised (leading and trailing blanks trimmed, runs of blanks as one, full-width and half-width and letter case treated alike); a database unique constraint blocks duplicates too, not only the code.
- Categories: a name of 1–30 characters, unique ignoring case; each can be open to requests or not. Deleting a category asks first and moves its songs to uncategorised; none are deleted. Uncategorised songs can be requested.
- At most 5,000 songs and 100 categories.
- Internal IDs are UUID v7; times are stored in UTC.

## Import
- Pick an Excel (`.xlsx`) or CSV (UTF-8, with or without a BOM) file on the song list page, up to 5 MB: the admin UI sends it to the Host for a preview (how many songs are added, updated and skipped, with the reasons), and only after confirming is it written in one transaction. The source file is never changed.
- The first row is the header, and columns are found by it: title (`歌名`, `title`, `song`; required), artist (`歌手`, `artist`, `singer`), category (`分類`, `category`) and link (`YouTube`, `連結`, `link`, `url`), ignoring case; other columns are ignored. Every sheet of an Excel file is read; without a category column, the sheet's name is the category.
- A song already there (the same song) is updated: the category and link filled in the file replace the stored ones, and blank cells never overwrite stored values. New categories are created along the way, open to requests by default.
- Skipped, with the reasons listed: no title, a title or artist too long, a category name too long (the whole row is left out rather than imported as uncategorised, since uncategorised songs are always open to requests), a link that is not a YouTube address, the same song as an earlier row of the file, past the song list's limit, a sheet that cannot be read (when the whole file adds up to more than 4 million cells, the sheets that do not fit count as such; each row and long texts count as extra cells), or the rows past the first 20,000 of a sheet, which are not read. Row numbers match what the spreadsheet shows.
- Importing the same file twice gives the same result.

## Requesting
- A viewer types `!點歌 text` in chat: the command is named 點歌 by default and shares the command table with other features (`songs.request`), so a name belongs to only one feature; who may use it follows the four shared levels.
- Matching: the text, normalised, equals a title exactly, or is "title artist" or "artist title". It is queued only when exactly one song matches; when several share the title, the viewer is asked to add the artist.
- Without an exact match, and while the request rule 比對打錯字、羅馬拼音、假名 (match typos, romaji and kana) is on (it is by default), matching is fuzzy, among songs in open categories (or uncategorised) only:
  - The text, titles and artists are first put in a form for matching: normalised, kana as romaji, blanks and punctuation removed, and `l` as `r` (romaji has no `l`, so "remon" and "れもん" both match "Lemon").
  - Closeness comes from the edit distance (0–1), the highest of the title alone, "title artist" and "artist title"; text holding a whole title (at least 2 characters) plus something more (such as a nickname for the artist) is at least 0.75.
  - When the closest song is at least 0.8 and at least 0.1 closer than the next one, it is queued, under the same rules as an exact match.
  - Otherwise the request waits for review: the closest song is suggested when it is at least 0.5, and nothing is suggested below that.
  - Zhuyin and pinyin are not matched.
- With the rule off, every request without an exact match waits for review, with no suggestion.
- At most 50 requests wait for review; once full, a request is treated as not found.
- Only songs in a category open to requests (or uncategorised) can be requested.
- The same song is never queued or singing twice at once.
- At most 100 songs wait in the queue.
- Each time a song is queued, its request count goes up by 1.
- The streamer can request a song by hand on the requests page, optionally for a viewer; requests by hand ignore whether the category is open. A song sung in the last 24 hours is marked 剛唱完 (just sung) and can still be added.
- Simulated events (`source=simulation`) and rehearsals never queue anything; the bot's own messages trigger nothing.
- A viewer's request entering the queue is told to the Host (`requested` in `start_requests`) so virtual avatar interactions start: from chat, channel points or random requests when queued, and one waiting for review when it is added to the queue; the streamer's manual requests and "draw another" do not count.
- With the module off, requests from chat are ignored; songs already queued stay.

## Request rules
- The rules apply to viewers' requests (from chat and channel points), not to the streamer's requests by hand or to queueing a review.
- Viewers who may not request: a login or display name, ignoring case; at most 200, each 1–25 characters, saved with blanks around and a leading `@` removed, and duplicates kept once. A request from a viewer on the list is always refused, before any matching.
- Requests per viewer at once (1–20, 2 by default): counts the viewer's singing, queued and in-review requests; at the limit the request is refused, before any matching.
- Days after a song was sung before it may be requested again (0–365, 3 by default, 0 for no wait): counted from the last-sung time; the reply gives the days left, rounded up.
- Categories open to requests: the same as the checkboxes on the song list page.
- When chat names a song, the screen shows when it was last sung (on by default): see Overlay; the rules page previews the hint.
- A changed rule applies to requests from then on; songs already queued are not affected.

## Review
- While requests wait for review, the requests page shows each one: what the viewer typed, the viewer, and the suggested song with its closeness. The title and artist fields start with the suggested song; they can be edited, or another song picked by searching the list.
- 加入待唱 (queue): queues the title and artist in the fields. If the list has that song it is used; otherwise the song is first added to the list (uncategorised), then queued. The streamer decided, so open categories do not matter, but the request is still the viewer's, not a request by hand. It is refused when the song is already queued or the queue is full; the review stays, and no song is added to the list.
- 略過 (skip): nothing is queued, and the review is deleted.
- Once queued or skipped, the review is deleted, with no record kept.

## Channel points and random requests
- The request rules page can pick a channel point reward as 點歌 (request): what the viewer types when redeeming it is taken as the text after `!點歌`, matched the same way, under the same request rules, and may wait for review. The queue marks it 頻道點數 (channel points).
- 隨機點歌 (random request) uses another reward, or the chat command `!隨機點歌` (named 隨機點歌 by default, `songs.random` in the shared command table, with the shared four levels of who may use it). It queues a song picked at random, under the request rules (blocked viewers, the per-viewer limit). The queue marks it 隨機抽歌 (random pick).
  - It picks only songs that are in a category open to requests (or uncategorised), not queued or singing, not in the same song's cooldown, and not picked at random within the random cooldown (0–365 days, 7 by default, 0 means no limit).
  - With 很久沒被點的比較容易抽到 (favour songs not requested for long) on (the default), each song's chance is weighted by the days since it was last requested (1 plus the days, counting at most 365; a song never requested weighs the most). Off, every song is equally likely.
  - With nothing to pick, it replies and refunds the points.
  - A queued song picked at random has 重新抽一首 (draw another): another song is drawn by the rules above (never the same one); its place, viewer and channel point redemption stay, its KEY goes back to 0, and the per-viewer limit and blocked viewers are not checked again. The song drawn away counts one request less and no longer counts as picked at random; the new one counts one more. With nothing else to draw, it says so and the song stays.
- The same reward cannot be both 點歌 and 隨機點歌.
- A song requested with channel points fulfils the redemption on Twitch only through 唱完了 (finished). Every other way out refunds the points: refused by the rules (including not found, several with that title, not open, already queued, queue full), skipped in review, removed from the queue, removed while being sung, a random request with nothing to pick, or a redemption that could not be stored. A review queued with 加入待唱 then follows the queue's ways out.
- Only rewards the toolkit made can be fulfilled or refunded. When a reward made in the Twitch dashboard is picked, the request rules page says to handle it on Twitch or take it over first on the channel points page. Taking it over moves the 點歌 and 隨機點歌 settings to the new reward, as it does for check-in and sounds.
- Redemptions of these two rewards are fulfilled or refunded only by song requests, never automatically by what they played.
- Each redemption is handled once; Twitch delivering it again queues nothing more. The outcome is stored in the same transaction as the request's state, then sent to Twitch: retried while Twitch is unreachable or busy (after 1, 2, 4, 8 and 16 seconds, then when EventSub connects again or at the next start if all fail). After a restart, outcomes not sent yet are sent. When a new sign-in or a missing permission is needed, it stays pending and is sent once Twitch is connected again.
- When Twitch refuses it (for example a reward the toolkit did not make), it is kept as failed without retrying, and the requests page lists which viewer and what they requested (as typed when it never got into the queue) have to be handled on Twitch; 知道了 (got it) clears the ones on screen.
- When a redemption that was not taken in has to be refunded and the outcome cannot be stored, it is tried again every minute until it is stored, the refund is sent directly, or the toolkit is closed. The refund is sent directly only once the database confirms that this redemption was received for the first time; until it can, nothing is sent, as its song may already be in the queue.
- Redemptions made while the program is closed or disconnected from Twitch are not received and not fetched later: no song is queued and nothing is refunded automatically; they have to be handled on Twitch's own page.
- When a reward is set to skip the redemption queue, its redemption arrives already fulfilled: the song is still queued (tried again every minute while it cannot be stored, until the toolkit is closed), nothing is sent to Twitch for it later, and a refused request cannot be refunded. The request rules page says so when such a reward is picked.
- Simulated redemptions (`source=simulation`), redemption status updates and redemptions while the module is off never queue anything and are not refunded. When Twitch tells of a refund before the redemption itself, that redemption queues nothing when it arrives.
- When a redemption is completed or refunded elsewhere (on Twitch, or on the redemption history page), the queued, singing or review entry holding it no longer says 頻道點數, and nothing is sent to Twitch for it when it is sung, removed or skipped later; a settlement being retried stops. Sung records stay as they are. It is found by its redemption ID, so it is found even after the reward is changed; simulated events are ignored.
- The channel points page's 用在 (used by) column shows 點歌 and 隨機點歌.

## Overlay
- `/overlay/songs/` (`?kind=songs`) shows the song being sung and up to 5 next ones (title, artist, who requested it), and is empty with nothing queued; viewers' words show as text only.
- After each change of the queue, and at start, the song module reads these under the same lock and hands them to the Host, so they go out in the order of the changes; the Host publishes `songs.queue` (the snapshot keeps only the latest), and the overlay reads only that. When the queue cannot be read, the 點歌 page is still told, and the overlay keeps the last one until the next change.
- It is listed in the OBS sources and, while the module is on, in the pre-stream checks; the 點歌 page header shows where it is in OBS.
- Title hints: when a chat message names a song sung before, the overlay shows `「歌名」N 天前唱過 · 換一首吧` ("sung N days ago, pick another"; days are calendar days in the overlay's time zone, and `今天唱過` is for today) for 8 seconds; a new hint replaces the one before.
  - Matching: the message and titles are folded as for fuzzy matching, and a message holding a whole title names it; when several do, the longest title wins. Titles too short are not looked for: English ones (and kana as romaji) need at least 4 letters, Chinese and Japanese ones at least 2 characters.
  - Only songs with a last-sung time that are not queued or singing are hinted, each song at most once in 60 seconds (kept in memory).
  - The request command's own message (`!點歌`, `!隨機點歌`, whether or not its sender may use it), the bot's own messages, simulated events, and chat with the rule off or the module off never hint.
  - The Host publishes `songs.hint` (title, artist, when it was last sung), not kept in the snapshot.

## Singing booth
- 練唱台 (singing booth) is a feature of its own (module `singing-booth`) that needs song requests on first, off by default. While it is on, Settings › Connections has a 雷虎練唱台 card: the address (`127.0.0.1:8765` by default; only `127.0.0.1` or `localhost` on this machine) and whether it is connected.
- The 練唱台 card on the 點歌 page shows beside its title whether the booth is connected; the song being sung and each queued one show their accompaniment state, read again every 5 seconds while the page is open and when the queue changes:
  - The booth's library is checked first: the same YouTube video; failing that, the same title (and the same artist when both have one; case and blanks do not count).
  - 已就緒 (ready): the accompaniment is done. 準備中 (preparing): downloading or making the accompaniment. 失敗 · 重試 (failed · retry): the download failed or was cancelled, or the accompaniment was not finished; retrying makes the accompaniment again for a downloaded song and downloads again one that is not.
  - Not in the library: with a YouTube link on the song list it shows 準備伴奏 (prepare accompaniment), which hands it to the booth to download and make the accompaniment; without a link it shows 練唱台沒有這首 (the booth does not have it).
  - 先準備接下來 3 首 (prepare the next 3 first) sends only the missing or failed ones among the first 3 queued; when the booth refuses one (for example, already in its download queue), its reason is shown.
- When the song being sung has its accompaniment ready, 練唱 (practise) opens it in the booth at the KEY kept on it.
- The Host can also open any queued song (once its accompaniment is ready), likewise at the KEY kept on that request: the page sends the request and the song it shows, and a request no longer queued or singing (missing, sung or removed), or whose song changed (drawn again), is refused, with nothing opened or prepared. Opening a queued song leaves its place and state as they were.
- Each queued or singing request keeps a KEY: a whole number from −6 to +6 (positive is up, negative down, 0 the original key; the booth's range). It is kept on the request, so the song's later requests all start at 0. Sung and removed requests no longer change; a value out of range is refused and the record stays as it was. After a change the 點歌 page reads it again.
- While the booth is on, the 正在演唱 (now singing) card has KEY up and down beside the title (−, the KEY, +), one step at a time, with the side at its limit disabled; it can be changed while the booth is not connected too, and is not shown while the booth is off. While a change is saved, that song's KEY and 練唱 are disabled. The KEY shown is always the one the Host reads back, so a late answer for the last song changes nothing on the next one; a refused change keeps the old value and says why.
- While the booth is connected, each row of 接下來 (up next) has a microphone (練唱：title), which opens that song in the booth once its accompaniment is ready. Practising from the card or a row sends the request and its song as they were when pressed.
- The 練唱台 page shows whether it is connected and the accompaniment states of the song being sung and the queue, and can open the booth in its own window; the booth's screen is never embedded in the admin UI.
- With the booth not running or not reachable, song requests work as usual, only without accompaniment states.
- The song list page's YouTube 連結 (YouTube links) card shows how many songs have a link; 幫沒有的找 (find the missing ones) hands the songs without a link (artist and title), 5 at a time, to the booth to search YouTube, taking the first video:
  - A sure find (the video title holds the whole song title, at least 2 characters, and the artist, when there is one, is in the title or the channel name) is saved to the song list at once.
  - The others are listed: with a video, 用這部 (use this one) or paste a link; with none found, paste a link. Saved links are checked as the song list checks them.
  - The song list is read again before saving: a link added by hand while searching is kept, and a song whose title or artist changed is listed for you to pick instead; leaving the page stops it, cancelling the search in flight.
  - With the booth off or not connected the button is disabled, saying to turn the booth on or connect it first. A title holding a YouTube address is not searched (the booth would read it as a whole playlist).

## State transitions
| From | Can become |
|---|---|
| Queued (`queued`) | Singing (`singing`), removed (`removed`) |
| Singing | Sung (`sung`), removed |
| Sung | Final |
| Removed | Final |

- At most one song is singing at a time. 唱完了 sends the ID of the request on screen, marks it sung, updates the song's last-sung time, then starts the first queued song; when that song is no longer the one singing (pressed twice, or pressed first in another window) it is refused and the next song is left alone; with nothing singing, any queued song can be started.
- Illegal transitions are refused, and the record stays as it was.
- The queue can be reordered by dragging; removing or starting a song leaves the others' order as it was.
- The sung list shows the latest sung first.
- The 正在演唱 (now singing) card shows how long the song has been sung, who requested it, how many channel points it cost, whether it was picked at random, and how many days ago it was last sung. When it was started and what it cost are kept on the request (the cost already while it waits for review), so the count goes on after a restart; an older record without them shows no time, and only "channel points" without the number. "Last sung" comes from the song list and changes only once a song is finished, so while a song is being sung it shows the time before. These go to the admin window only, not to the overlay.
- The 點歌 page's three 今天 (today) tiles: 今天唱了 (sung today) and 觀眾點的 (requested by viewers, leaving out the streamer's own) count only songs finished on today's local date, from the latest 50 sung; when all 50 are from today both get a "+" for "at least". 隨機冷卻 (random cooldown) is the request rules' days, "不限" (no limit) for 0 and "—" when it cannot be read. Left open past midnight, the page counts again within a minute. 上次唱 (last sung) in the add results counts the last 24 hours as today (as on the song list page), unlike the calendar day here: a song sung at 23:50 last night shows 今天 there at 00:10, but is not counted here.
- The queue shows about how many minutes until each song starts, and its heading about how long all of it takes. Songs have no stored length, so each one counts as the median time the latest 10 sung songs (those under 30 seconds left out) took from start to finish, or 4 minutes while there is no such record; the time already sung is taken off the current one.
- The song list marks songs still within the days of the same-song cooldown as 冷卻中 (cooling down).

## Replies
- While the chat bot is on, it replies to each request with the result: queued (at which place), picked at random (at which place), nothing to pick, waiting for review, not found, several with that title, not open to requests, already queued, the queue full, over the per-viewer limit, sung too recently, or not allowed to request. The texts are changed on the 機器人回覆 (bot replies) tab of the request rules page (at most 500 characters each; an empty one posts nothing) and may use `{觀眾}`, `{歌名}`, `{歌手}`, `{順位}`, `{輸入}` and `{天數}`, fixed replacements only.
- Replies go through the chat bot's queue and follow its posting rules (it never triggers itself, keeps to the rate limit, sends nothing for simulated events); with the chat bot off nothing is replied, and requests are still queued.
- What viewers typed and song titles are shown and sent as text only, never read as variables.

## Data
- Songs, categories, requests (including whether picked at random, the channel point redemption and the KEY), reviews, and the redemption outcomes to send to Twitch (fulfil or refund, the sending state, the viewer's name and what they typed) are kept in the module's own tables; the reply texts and request rules (including the two rewards) under `songs` in `settings.json`; the command name and who may use it in the shared command table; the booth's address under `singing_booth` in `settings.json`.

## Acceptance
- A song is stored only once (the database blocks it too); deleting a category deletes no songs; the import's preview, deduplication and skip reasons are visible, blank cells never overwrite stored values, and importing the same file twice gives the same result.
- Requests are queued by matching, open categories, no duplicates and the limit; requests by hand ignore open categories; request counts go up per request.
- Each request rule has tests; a changed rule applies to later requests, and songs already queued are not affected.
- Fuzzy matching has tests: common typos, romaji and kana matching each other, and the artist before or after the title; uncertain or unmatched requests wait for review, and each review action updates the queue and the song list.
- Requests with channel points follow the same matching and rules; only 唱完了 fulfils the redemption and every other way out refunds it; a redemption Twitch delivers again is handled once; outcomes not sent are retried and sent after a restart; taking over a reward moves the settings.
- Random requests pick only open songs that are not queued and not in a cooldown, favouring songs not requested for long; with nothing to pick, the points are refunded.
- States change only as in the table above; at most one song is singing; 唱完了 updates the last-sung time.
- The song overlay follows each change, showing the song being sung and the next 5, empty with nothing queued, viewers' words as text only.
- Title hints come only for songs sung before that are not queued or singing, at most once per song in 60 seconds; request commands, the bot's own messages and simulated events never trigger one, and with the rule off there are none.
- Finding links saves only sure finds, and lets you pick or paste the rest; it is disabled while the booth is not connected.
- Only queued and singing requests take a KEY, from −6 to +6, and a refused change leaves the record as it was; old records after the upgrade and new requests start at 0, drawing another song puts it back to 0, and it survives a restart.
- Practising opens a song at its request's KEY; a request sung, removed or with another song is refused, with nothing opened or prepared; opening a queued song leaves the queue as it was.
- The booth is only reached at an address on this machine; with it not running, song requests work as usual, only without accompaniment states; accompaniment states, preparing and practising are tested against a fake booth.
- Simulated events and redemptions, rehearsals and the bot's own messages never queue anything; with the chat bot off nothing is replied but requests are still queued.
- All of the above have tests (the repository on real SQLite).
