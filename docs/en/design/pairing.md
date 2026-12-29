<!-- source: docs/design/pairing.md source-sha256: 8eabd8d15c4529ce870556047a60a798f3b33bcffb340cc093d9d3c83b43b841 -->
[繁體中文](../../design/pairing.md) | **English**

# Pairing: phone console and OBS dock

Status: design decided (2026-11-29). Stage 1 of section 11, the local console, is done; stage 2, opening it to the local network, is not. The rules in force are in [architecture.md](../architecture.md) ("local API security"); proposal B in section 10 needs approval before it applies.

## 1. Goal and scope

Let two kinds of browser operate the toolkit from outside the admin window:

- **OBS dock**: an OBS "custom browser dock", on the same computer as the toolkit.
- **Phone browser**: on the same LAN as the computer. Opening to the LAN is a separate, later change, off by default.

Together they are the "console". A second computer on the same LAN pairs the same way as a phone; it has no separate design.

Not doing: a native phone app, access over the internet (no tunnel, relay or UPnP), cloud accounts, multiple users and roles, any new permission for overlays.

## 2. Today

The Host binds only `127.0.0.1`. The admin API needs the per-launch admin token (`Authorization: Bearer`); the token reaches only the admin window, over Tauri IPC, and stays in memory. `/ws/admin` checks the token in the first message. Host header and Origin have allowlists, and the API has no CORS.

A normal browser has no Tauri IPC, so it cannot get the token, and putting the token in a URL or having the user copy it is not acceptable. The console therefore needs a different credential.

## 3. Architecture: a separate console port

The console is served by a **second listening port** with its own router. The main port (`47810`) does not change at all.

| | Main port | Console port |
|---|---|---|
| Bind address | only ever `127.0.0.1` | `127.0.0.1`; later optionally one LAN address too |
| Content | admin UI, overlays, templates, media, the whole admin API | console page, pairing, allowlisted API, console WebSocket |
| Credential | admin token (reads no cookie) | the device's session cookie (does not accept the admin token) |
| Default | running | off; listens only after the user turns the console on |

Default port `47820` (dev builds `47821`), stored in `settings.json`. If it is taken, the console does not start, the admin window shows why and lets the user change the port; the main Host is unaffected.

**Why not share the main port:** cookie authentication is attached by the browser automatically. Overlays, user templates and imported animation packs share an origin with the admin API; today they have no permission because they have no token. With cookies, any same-origin page opened in a paired browser (including an overlay with a vulnerability) would simply have the permission. With a separate port:

- The origin of overlays and templates is not the console origin, so their state-changing requests are stopped by the Origin check and they cannot read responses (no CORS).
- LAN access affects only the console port. Overlays, media files and the admin-token API never appear on the LAN.
- A feature that is not on the console allowlist does not exist on this port.

The cost is one more port setting, and the Host has to start a second listener.

## 4. Pairing flow

1. In the admin window, "Settings › Console", press "Add device". The Host creates a one-time pairing code and shows it together with the console URL.
2. The device opens the console URL. Without a valid session it only sees the pairing screen: enter the pairing code and a device name.
3. The device sends `POST /pair` (`{ "code", "name" }`). If correct, the Host replies with `Set-Cookie` and the code is void at once.
4. The admin window says "Paired: <name>" and the device list gains an entry.

### Pairing code

- 8 digits (so a phone can show the numeric keypad), from the system random generator.
- Expires after 5 minutes; void after one use; void after 5 wrong attempts.
- Only one is valid at a time; pressing "Add device" again replaces it. Closing the pairing dialog also voids it.
- Kept in memory only, compared in constant time, never logged.
- With no valid code, `/pair` always fails; the response does not distinguish "wrong", "expired" and "none".
- The code is never put in a URL (neither query nor fragment).

### Session cookie

- 32 bytes from the system random generator. `HttpOnly; SameSite=Strict; Path=/; Max-Age=` 400 days. The name carries the port (`st_console_47820`) so release and dev builds do not overwrite each other.
- The Host stores only the SHA-256 hash, with device ID, name, creation time and last-used time, in `paired-devices.json` in the data folder.
  - Not in the database: backups include the database, and restoring an old backup would bring revoked devices back. This file is not part of backups.
  - The cookie value itself exists only in the device's cookie store; the Host does not keep it.
  - The file is written to a temporary file and then renamed, so a crash cannot leave half a file. Pairing and revocation are written at once; "last used" is kept in memory and written at most every 5 minutes, not on every request.
- Expires after 90 days without use; the device must pair again.
- At most 10 devices. When full, one has to be revoked first.
- Changing the console port (the cookies belong to the old one) revokes every device and voids the pairing code. `paired-devices.json` also records the port the devices paired on; when the console listens on another port (a restored older `settings.json`, say), every device is revoked before anything is served.
- The device name is external input: 1–40 characters, control, bidi format and zero-width characters removed, refused with a line break (U+2028 and U+2029 included); escaped when shown.
- Sessions stay valid across Host restarts (the OBS dock does not need pairing before every stream).

### OBS dock

1. Turn on the console in the admin window and press "Copy URL" to get `http://127.0.0.1:47820/`.
2. In OBS, "Docks › Custom Browser Docks", paste the URL.
3. Enter the pairing code in the dock.

The URL always uses `127.0.0.1` (`localhost` has a separate set of cookies). The URL holds no credential, so seeing it is useless.

Dock cookies are stored in `%APPDATA%\obs-studio\plugin_config\obs-browser\obs_profile_cookies`. Checked in a real OBS on 2026-11-30 with a dev build (console port `47821`):

| Action | Result |
|---|---|
| Enter the pairing code in the dock | Paired; a wrong code shows an error message |
| Restart OBS | Stays paired |
| Restart the toolkit | Stays paired; the dock first says it cannot connect and recovers once the toolkit is back |
| Switch OBS profile | The dock is still there and stays paired |
| Revoke every device | The dock returns to the pairing screen |
| Move `obs_profile_cookies` away while OBS is closed | Has to pair again |

The OBS source (`frontend/widgets/OBSBasic_Browser.cpp`) had suggested cookies are kept per profile, so that switching profile would require pairing again; in practice switching profile does not affect pairing.

### Phone (after LAN access exists)

1. In the admin window, turn on "Allow LAN devices" and pick the LAN address to bind.
2. On the phone, open the shown `http://192.168.x.x:47820/` and enter the pairing code.

Rules:

- Bind only the one private IPv4 the user picked (`10/8`, `172.16/12`, `192.168/16`); never `0.0.0.0`, a public address or IPv6.
- The console on `127.0.0.1` keeps listening.
- If the computer's LAN address changes: the LAN listener stops and the admin window asks to pick again; the phone's cookie belongs to the old address, so it pairs again. A fixed address on the router avoids this.
- Windows Firewall asks the first time; the toolkit does not add firewall rules itself.
- Turning the switch off stops the LAN listener at once and disconnects LAN clients.

**Risk of plain HTTP:** there is no TLS on the LAN. Someone who can watch traffic on the same network can see the pairing code and the session cookie, and then use the console's allowlisted features. The switch must say "turn on only on a home network you trust". Browser features that need a secure context (clipboard, keeping the screen awake and so on) are also unavailable on the phone. A self-signed certificate would make the phone show warnings and teach the user to ignore them, so it is not used.

## 5. Revoking

- "Settings › Console" lists devices: name, paired time, last used; each can be revoked, and there is "Revoke all".
- Revocation takes effect immediately: the hash is deleted, the device's open WebSocket is closed, later requests get 401.
- When a revocation cannot be written to the file (another program holds it, for example), it still takes effect at once for this run. The Host writes it again every minute, and until it is saved the settings page warns that the device may work again after a restart.
- The device returns to the pairing screen.
- Turning the console off only stops listening; pairings are kept.
- Pairing management exists only in the main port's admin API (needs the admin token): `/api/admin/console/*`. The console port has no endpoint that adds, lists or revokes devices, so a device cannot pair another device.

## 6. Request checks (CSRF and Origin)

Every request on the console port is checked in this order:

1. **Host header**: accept only `127.0.0.1:<console port>`, `localhost:<console port>`, and with LAN on also the bound `<address>:<port>`. Blocks DNS rebinding.
2. **Origin**: state-changing requests and WebSockets must carry an Origin equal to the `http://` origin of one of those addresses. Missing or `null` is refused. Dev builds also accept the Vite origin.
3. **Custom header**: state-changing requests must carry `X-Toolkit-Console: 1`. A form cannot send custom headers; a cross-origin fetch is preflighted first, and we have no CORS.
4. **Session**: everything except the console's static files and `/pair` needs a valid cookie, else 401.
5. **Allowlist**: allowed endpoints are listed as method and route pattern; any other path gets 404, and a listed path with a method that is not allowed gets 405. A new endpoint is not on the list by default.

Also:

- `/pair` goes through checks 1–3 too, and accepts only `application/json`.
- `GET` must not change any state. Cookies are not separated by port, so a `GET` from a page on another port of the same computer carries the cookie, but with no CORS it cannot read the response.
- The console page sends a strict CSP: like `/admin`, but without IPC, framing no page, plus `frame-ancestors 'none'` (another port on the same host counts as the same site, so `SameSite=Strict` does not stop click-jacking through a frame).
- The WebSocket checks Origin and cookie before the upgrade. Event types have their own allowlist; new events are not sent by default.

**Limit of cookies not being separated by port:** the browser also sends this cookie to other ports of the same host. The main port reads no cookies. A malicious program on the same computer that runs a server and gets the dock or phone to open it could obtain the cookie; this design does not defend against that, because a program able to do so can already read the user's data directly.

## 7. What the console can do

The first version holds only "things pressed during a stream":

| Allowed | Not allowed |
|---|---|
| connection status, chat messages | any setting (including module switches, ports, the console itself) |
| presentation queue: skip, emergency stop | Twitch sign-in, sign-out, Client ID |
| sound and music playback control | OBS address and password |
| counters, marathon, break screen | backup, restore, import, file upload |
| OBS scene switching | deleting any data, clearing records, editing templates and rewards |
| sending chat messages | log files and diagnostics report, update checks, pairing management |

The endpoint-by-endpoint list is fixed during implementation; for each added endpoint, confirm its response holds no secrets. Starting or stopping the stream or recording is not in the first version.

## 8. Never allowed

- Overlays, user templates and preview iframes get no admin or console permission; the console port serves no overlay or template routes.
- The main port binds nothing but `127.0.0.1` and accepts no session cookie.
- The admin token does not leave the admin window: not given to the console, not in a URL, not in a cookie.
- Session credentials and pairing codes are not put in `localStorage`, `sessionStorage`, IndexedDB, URLs, log files, diagnostics reports or backups.
- OAuth tokens and passwords are never sent to the console.
- No CORS. LAN off by default.

## 9. Logging

Log successful pairing, revocation, a code voided for too many wrong attempts, and the console and LAN switches, with device name and ID. Never log the pairing code, cookie or hash; request logs do not include the `Cookie` header.

## 10. Proposed changes to the `AGENTS.md` security rules

Proposals A and C to F were applied with the local console. Proposal B is not applied; once approved, it changes in the same PR that opens the console to the local network, and [architecture.md](../architecture.md) and [dev.md](../dev.md) are updated with it. All concern the `Security` item under Hard rules.

**Proposal A (bind address)**, replaces `bind HTTP/WebSocket to 127.0.0.1 only.`:

```text
The main listener (admin, overlays, templates, admin API) binds to `127.0.0.1` only. The optional console listener (paired OBS dock or browser) is a separate port with its own router, off by default, bound to `127.0.0.1`.
```

**Proposal B (LAN, applied only with the LAN change)**, after proposal A:

```text
Only the console listener may additionally bind one private IPv4 address the user picked, behind an explicit opt-in; never `0.0.0.0`, a public address or the main listener.
```

**Proposal C (console credential)**, after the admin token sentence:

```text
The console listener never accepts the admin token and the main listener never reads cookies. Console access needs a per-device session cookie (`HttpOnly`, `SameSite=Strict`) obtained with a single-use, short-lived, attempt-limited pairing code shown in the admin window; the Host stores only its hash, outside the database and backups, and revocation takes effect immediately. The console allows only listed method and route pairs (default deny) and never settings, secrets, file import, data deletion or pairing management. State-changing console requests and WebSockets require an allowed `Origin`, and state-changing requests also require the `X-Toolkit-Console` header.
```

**Proposal D (CSP and CORS)**, after the CORS sentence:

```text
The console has no CORS either and sends a strict CSP with `frame-ancestors 'none'`.
```

**Proposal E (overlays)**, after the overlay sentence:

```text
The console listener serves no overlay or template routes.
```

**Proposal F (secret storage)**, after the token sentence:

```text
Pairing codes stay in memory; console session values never go into localStorage, URLs, logs or backups.
```

The other rules (Host and Origin checks, admin token, iframe sandbox, Credential Manager) do not change.

## 11. Stages and checks

1. **Local console** (usable as an OBS dock): listener, pairing, revoking, allowlist, console page. Screens are settled in the prototype first.
2. **LAN access** (usable from a phone).

What to check:

- A code that expired, was used, or was mistyped 5 times fails; when two devices race for one code, only one succeeds.
- After revocation HTTP returns 401 and the open WebSocket is closed.
- A wrong Host, a wrong or missing Origin and a missing custom header are each refused.
- A state-changing request from the main port's origin to the console is refused; a console cookie on the main port's admin API gets 401; the admin token on the console gets 401.
- Enumerate every admin route: anything not allowlisted gets 404 or 405.
- Backup files do not contain `paired-devices.json`; logs contain no pairing code or cookie.
- On a real machine: the dock stays paired after restarting OBS and after restarting the toolkit.

## 12. Decided (2026-11-29)

- The console uses a separate port and does not share the main port.
- The feature range is as in section 7; starting or stopping the stream or recording, redemption fulfil/refund and polls are not in the first version.
- Plain HTTP is accepted on the LAN: off by default, bound to one private IPv4 only, with a warning next to the switch.
- A session expires after 90 days idle; at most 10 devices.
- Pairing needs no extra "Allow" on the computer.
- No QR code in the first version.
- This document lives in `docs/design/`, and "documentation rules" in [dev.md](../dev.md) lists the folder.
