<!-- source: docs/modules/checkin.md source-sha256: 049dbc9edb31fcb015d4ace0e784d508692fb68cd40b85a8339f180b5e91aef1 -->
[繁體中文](../../modules/checkin.md) | **English**

# Daily check-in

A complex module (see [architecture.md](../architecture.md) §3). This document covers only rules and acceptance.

## Rules
- A viewer checks in by typing `!<command>` in chat: only the first word of the message counts, and ASCII letters ignore case. The command (default `打卡`, stored without the `!`) and who may use it (default everyone) live in the shared chat command table ([architecture.md](../architecture.md) "Chat commands"); a name another feature's command has is refused when saving, saying who has it. Someone not allowed typing the command does not check in; the broadcaster always may.
- A channel points reward can also be chosen in the settings (its Twitch reward ID is stored; the list is read from Twitch): redeeming it checks the viewer in. The check-in module receives redemption records' `RedemptionRecorded` through the outbox; with no reward set, or for any other reward, nothing is checked in. A refunded redemption does not undo the check-in. While redemption records are disabled, redemptions are not recorded, so checking in with channel points stops working too (turning it off warns about this).
- One redemption checks in only once: handled event IDs are kept in an inbox, written in the same transaction as the check-in, so redelivery changes nothing.
- A viewer counts once per business day, whether the command or the redemption came first. A unique constraint in the database (viewer + business day) also blocks repeats, not just the code.
- Viewers are identified by their Twitch user ID (renaming does not matter); internal IDs are UUID v7, with the Twitch user ID stored in its own column. The name kept is the latest one seen.
- Simulated events (`source=simulation`) are never written to check-in records.
- Each recorded check-in (command, redemption, manual or past-day entry; not a repeat on the same business day, and several days back-filled at once count as one) is told to the Host (`checked_in` in `checkin::start`, in the same place as `checkin.changed`) so virtual avatar interactions start. The simulator's check-in is started by the Host itself; the card style's test on OBS starts nothing.
- Redemptions made while the program is closed or disconnected from Twitch are not received and not fetched later: they give no stamp and have to be completed or refunded on Twitch's own page; redemptions received while it runs but not yet handled are applied after a restart, counted for the business day of the redemption.
- While the module is disabled, chat check-in commands are dropped, like other in-memory events; existing records are kept.
- When a chat check-in fails to write (for example, the database is briefly busy), it is retried after 1, 2 and 4 seconds while later check-ins wait in order; if it still fails, it is logged, the number of such failures since this start is returned as `failed_writes` with the viewer list, and the check-in page shows a notice.
- Disabling offers "pause" or "off" ([architecture.md](../architecture.md) §4):
  - Pause: redemptions stay in the outbox and retries are not counted; the settings page shows how many are waiting and when the oldest was redeemed; after re-enabling they check in in order, on the business day of each redemption.
  - Off: a warning comes first; redemptions from the disabled period (including those kept while paused) are marked skipped and never applied after re-enabling. Switching from pause to off skips the kept ones too.
- A redemption that keeps failing (5 attempts) moves to the failed list and no longer holds back later ones; the settings page lists it with "retry" (attempts start over) and "skip", which asks first because it cannot be undone.
- Times are stored in UTC; when an event's time cannot be read, the time it was received is used.

## Admin UI
- The home "check-in" tile and drawer show how many viewers checked in today (the current business day) and the latest few; the drawer also shows how many of them have a full card now, each recent viewer's "stamps / slots", and the redemptions that kept failing (retry or skip, as in settings). The full-card count and the progress come from the lifetime total, so later back-fills and slot changes count again. The full page lists each viewer's total, stamp card and last check-in day, searchable by login or display name; the card shows a dot per slot up to 20 slots and a bar above, both with "stamps / slots".
- While some redemptions keep failing, the home "pending" list says how many and opens the check-in drawer; the item goes once they are handled (retried successfully or skipped). Home shows them without the drawer open, sharing one copy with the drawer and the settings page: whenever the waiting or failed redemptions change, the Host publishes `checkin.outbox` on the admin window's event connection (only the latest kept, admin only), with no polling; home does not show them while the check-in module is off.
- The broadcaster can register a known viewer for today or back-fill past business days (recorded at the start of that day). Each row of the full page has "register today", and the button beside it opens a calendar for back-fills: days already checked in are ringed and cannot be picked, and several days can be picked at once.
- The days sent together are all registered or none are (`dates` of `POST /api/admin/checkin/viewers/{id}/check-ins`; empty means today): one day in the future or before 2011-01-01 refuses them all. Manual check-ins and back-fills follow the same once-per-business-day rule; days already checked in are skipped, and `added` in the answer is how many days were newly registered. When none were, a notice says "already checked in"; it is not an error. Back-filling several days at once shows one stamp card (the result after all of them) and starts the virtual avatar's interaction once.
- The viewer list's details dialog can register and back-fill check-ins (one day at a time) and deduct stamps too, with the same routes and rules; for a viewer who never checked in the Host adds them first (`checkin::ensure_viewer`, total 0).
- Viewer names are shown as text only. Deleting or editing single records and exporting are not offered; the lifetime total cannot be edited.
- The full page also shows each viewer's available stamps, which can be spent (e.g. one press when a full card buys a song request), with an optional reason; the change log opens in a dialog from a button at the top right of the full page and lists the latest 100 deductions (time, viewer, stamps, reason). See "Stamps" below.

## OBS stamp card
- `/overlay/checkin/`: a successful check-in shows the viewer's name, avatar and stamp card, with a different effect when the card fills up; many check-ins at once show one card at a time, in order; repeat check-ins on the same day show nothing by default, and the card style can choose to show them (nothing is recorded; a redelivered redemption event never shows again).
- Card style (the 卡片樣式 tab): a built-in preset (簡約 simple, 手帳 journal), a background color or image, a stamp color or image, slots per row (only numbers that fill every row are offered; a saved one that no longer does is kept), a title and a description (they may hold `#觀眾#` `#章數#` `#次數#` `#格數#`, filled in by the Host and shown by the overlay as text only), and the entry animation (slide, fade, pop or none; with none the stamp stays still too); an animation pack (a zip of HTML, CSS, images, fonts and sounds, with no code) can also be uploaded and picked like a preset, 格式說明 (format help) says what a zip may hold, and 下載範例 (download sample) saves a sample pack that uploads unchanged (the journal one while the journal style is picked, otherwise the simple one). The preview is 2:1 like the suggested OBS size; with few slots per row and many slots, the built-in card shrinks until all of it fits. The preview replays only on the replay button, a new entry animation or the other preview case; other changes just update it. After saving, the next card uses the new style; 在 OBS 試播 (test in OBS) queues a sample card in the saved style without recording anything. Images may only be PNG, JPG, GIF or WebP (no SVG), the extension must match the start of the file, at most 5 MB; they are stored in the data folder's `checkin/` and backed up and restored with the rest.
- Each row of the full page can push the viewer's stamp card to the screen (queued on the presentation queue, no check-in recorded); 隱藏畫面卡片 at the top takes the card on screen away at once.
- The simulator in the drawer tests the overlay without writing records. Details in [architecture.md](../architecture.md) "Stamp card overlay".

## Import
- Pick a JSON file on the full page: the admin UI reads the file and sends its content to the Host for a preview (how many viewers would be added or updated, and how many entries would be skipped, with reasons), and writes it in one transaction only after confirmation. The original file is never changed. Files are limited to 5 MB.
- Format: a JSON object keyed by Twitch user ID, where each entry may have:
  - `totalCheckIns` (required, an integer from 0 to 1,000,000,000): the total.
  - `lastName` or `name`: the display name (`lastName` wins when both exist); a new viewer's login stays unknown until they check in.
  - `profileImage`: avatar URL, accepted only from Twitch's image CDN, never replacing a known avatar.
  - `lastCheckInDate` (`YYYY-MM-DD`): the last check-in day, read as a date with no time zone conversion; left empty when missing. It never blocks checking in that day.
  - `stamps`, `isOwner`, `excluded`; any other field is ignored.
- Skipped and listed with a reason: a non-numeric key, `isOwner` or `excluded` set to `true`, a missing or invalid `totalCheckIns`, a `lastCheckInDate` that is not a date.
- The imported total is stored as the viewer's baseline, which a later import overwrites, so importing the same file twice gives the same result. The displayed total = baseline + check-ins recorded by the toolkit; the stamp card is recalculated from it, never taken from the file's `stamps`; the last check-in day is the later of the baseline date and the toolkit's records.
- Known viewers keep their current names.

```json
{
  "12345678": { "totalCheckIns": 23, "lastName": "Viewer name", "lastCheckInDate": "2026-10-31" },
  "87654321": { "totalCheckIns": 5, "name": "Someone else", "excluded": true }
}
```

## Business day
- Settings: time zone (IANA, default the computer's own, `UTC` when it has no name) and reset hour (local 0–23, default 0).
- The business day comes from the time the event happened (`occurredAt`), not from processing time: the date of the local time minus the reset hour. Example: with a 6 o'clock reset, 5 a.m. on 11/17 still counts as 11/16.
- Daylight saving time: when the reset hour does not exist locally (the skipped hour), the day starts when the clock reaches that time again; in a repeated hour, the first occurrence counts.
- Changing the time zone or reset hour: a check-in is a repeat when the viewer already has a record for its business day, or a record inside that business day's time range under the new settings. So a settings change never counts the same day twice; it may count one less (when an old record's business-day label equals a different day under the new settings).
- Values in the settings file that cannot be used fall back to their defaults one by one; the admin API rejects invalid values (`checkin.invalid_settings`).

## Stamp card
- Not stored; derived from the total: 0 stamps for a total of 0, otherwise `(total - 1) % slots + 1`. A just-completed card shows every slot; the next check-in starts a new card.
- The number of slots is a setting (1–100, default 10); after it changes, every viewer's card is recalculated at once.

## Stamps
- Available stamps = lifetime total − stamps deducted, shown as 0 at least. Deducting never changes the lifetime total, and the stamp card is still worked out from the total.
- Each deduction takes 1 or more and at most what is available, never going below 0; a deduction above that is refused, saying how many are left. Deductions are handled one at a time in order with the check-ins, and the check and the write share one transaction, so two presses at once never go below 0 either.
- Deductions are stored in `checkin_deductions` (viewer, stamps, reason, time) and backed up with the database; they cannot be deleted or edited.
- When an import brings the total below what was deducted, the available stamps show 0 and the change log stays as it is.
- Trading a full card for a song request automatically is not built (done by hand for now).

## Acceptance
- Repeated check-ins on the same business day are not counted again; the business day follows the configured time zone and reset hour, judged from the time the event happened.
- After the time zone or reset hour changes, a viewer who already checked in that day is not counted again.
- One redemption checks in only once (redelivery included); a chat check-in followed by a redemption on the same day counts once; a redemption delivered late counts for the business day it was redeemed.
- After pausing and re-enabling, redemptions from that period are applied in order, on the day each was redeemed; after turning it off and re-enabling, they are not applied.
- Events past the retry limit move to the failed list and do not hold back later events.
- Manual check-ins and back-fills follow the same once-per-business-day rule; a repeat shows a notice and is not counted again. After the number of card slots changes, every viewer's card is recalculated at once.
- Import: the original file is unchanged; viewers are matched by Twitch user ID, and importing the same data again adds nothing; skipped entries are listed with reasons in the preview; the total is `totalCheckIns` plus the check-ins the toolkit recorded, and stamp cards are recalculated from it; the last check-in day is the later of `lastCheckInDate` and the toolkit's records, and stays empty when neither has one; the imported date never blocks checking in on that day.
- Simulated events are never written to check-in records; nothing is recorded while the module is disabled.
- Deductions: never below 0 (two at once included); the lifetime total and the stamp card stay as they are; when an import brings the total below what was deducted, the available stamps show 0 and the change log stays.
- All of the above are tested (the repository against a real SQLite database).
