<!-- source: docs/modules/redemption.md source-sha256: a74a0e2f54c194ad4793a3348c708552eebffcc3c17235111cd0fb98a969d537 -->
[繁體中文](../../modules/redemption.md) | **English**

# Redemption records

A complex module (see [architecture.md](../architecture.md) §3). This document covers only rules, status transitions and acceptance.

## Rules
- When a viewer redeems a custom channel points reward, one record is stored: viewer, reward name, points, the text the viewer typed, redemption time and status.
- One record per Twitch redemption ID. A unique constraint in the database also blocks duplicates, not only the code.
- The internal ID is a UUID v7; the Twitch redemption ID is kept in its own column.
- The status follows Twitch (EventSub `channel.channel_points_custom_reward_redemption.add` and `.update`).
- When a status update arrives before the redemption itself, the update carries the whole redemption and creates the record; the redemption event that arrives later counts as a duplicate and changes nothing.
- A redemption event received again changes nothing.
- Simulated events (`source=simulation`) are never stored.
- When a write fails (for example, the database is briefly busy), it is retried after 1, 2 and 4 seconds while later events wait in order; if it still fails, it is logged, the number of such failures since this start is returned as `failed_writes` with the list, and the redemptions page shows a notice.
- Redemptions received while the module is disabled are dropped, like other in-memory events; stored records are kept.
- When a record is first stored (whether the redemption event or a status update created it), `RedemptionRecorded` is published through the outbox in the same transaction, with `occurredAt` set to the redemption time; repeated events and status updates publish nothing more.
- The viewer's text is stored as-is and escaped when shown.
- Times are stored in UTC; when Twitch's redemption time cannot be read, the time received is used.

## Settling by what played
- A redemption that queued a reward sound or reward media while the switch on the 兌換時播放 page was on gets a settlement (in the same transaction as the record), with how many parts to wait for (1 or 2). Only new, unfulfilled redemptions are settled.
- Each stored playback result (check-in cards do not count) triggers a decision: refunded as soon as one part did not play (file missing, skipped, cleared, emergency stop, turned down by a full queue, overlay not open), fulfilled once all played.
- The decision and its "decided" mark are in one transaction, tried both when the redemption is stored and when a result is stored; only the first to mark it sends, so each is sent once, also when a result arrives first.
- A 404 from Twitch (no longer waiting) counts as done, and the redemption's status is read back into the record (the same for the 「完成」 and 「退還」 buttons on the redemption records page and for song requests); when the redemption cannot be found then either, it is recorded as not settled (`rewards.not_found`) and not tried again; a reward the toolkit did not make, a sign-in without the scope and being signed out are not tried again; an unreachable or busy Twitch is retried, and a final failure keeps its error code on the settlement, which the redemption records show.
- After an app restart: decided ones whose sending has not finished are sent again; waiting ones are settled after 30 seconds, and a part lost to the restart counts as not played, so they are refunded. While the module is disabled, playback results stay in the outbox, so settling waits until 30 seconds after it is enabled. If its switch changes again within those 30 seconds, the wait starts over.

## Status transitions
| From | Can become |
|---|---|
| Unfulfilled (`unfulfilled`) | Fulfilled (`fulfilled`), refunded (`canceled`) |
| Unknown (`unknown`) | Unfulfilled, fulfilled, refunded |
| Fulfilled | Nothing else |
| Refunded | Nothing else; never valid again |

- Receiving the same status again is not a transition; the record stays the same.
- An invalid transition is rejected, the record stays as it was, and it is logged as `redemption.invalid_transition` (with the Twitch redemption ID and both statuses, never the viewer's text).
- A status value Twitch sends that is not recognized is stored as `unknown` without an error; a known status received later updates it per the table above. A known status is never overwritten by `unknown`.

## Acceptance
- The same redemption ID received again leaves one record.
- Statuses change only as in the table; refunded never becomes valid again; invalid transitions are rejected and logged.
- An `unknown` status is stored without an error.
- When a status update arrives before the redemption itself, no data is lost and the status does not go back.
- Simulated events create no records; nor does anything while the module is disabled.
- Browsing: filter by redemption time range, viewer (part of the login or display name), part of the reward name and status, newest first, in pages; an empty state when there are no records; the viewer's text is escaped when shown.
- Waiting counts (the red number in the navigation, the 「未完成」 count on the redemption records page, 「還沒處理的兌換」 on the home page) count only rewards the toolkit made, that is, redemptions the toolkit can fulfill or refund; the Host reads the reward list from Twitch and keeps it, reading it again after a reward is added, edited, taken over or deleted, or the Client ID changes. When signed out, without permission to manage redemptions, or when reading from Twitch fails, every unfulfilled redemption counts as before; after a failed read Twitch is not asked again for 30 seconds; a list read successfully but empty counts 0. The redemption records list and its filter results are not affected.
- Settling by what played: fulfilled when everything played, refunded when one part did not; check-in cards do not count; a redelivered result does not send again; a temporary Twitch failure is retried, a refusal is not and its reason is kept; after a restart, unsent ones are sent and lost ones settled.
- All of the above are tested (the repository with real SQLite).
