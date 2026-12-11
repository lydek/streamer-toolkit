# AGENTS.md

Streamer Toolkit: a local-first Twitch streaming toolkit for Windows. Goal: feature-first, fast iteration. Build toward the prototype design one phase at a time, one issue at a time.

## Read first
- `docs/scope.md`: the goal, the phases and what not to build.
- `docs/architecture.md`: DDD + Clean Architecture rules; complex vs thin modules.
- `docs/decisions.md`: tech stack and when each item is adopted.
- `docs/dev.md`: setup, tests, security constraints, documentation rules.
- `docs/modules/<module>.md`: rules for complex modules, when present.
- `prototype/ui-v2.html`: the single-file clickable UI prototype, the earlier design target; view it over http from the repo root (`docs/dev.md`). A screen marked "moved to the prototype app" in it is no longer changed there.
- `apps/web/prototype/`: the prototype app (the app's own pages with a faked Host). Every screen of the single file has been moved here, so each screen has two copies until it is confirmed to match and gets marked in the single file; change design here first, and a marked screen only here (`docs/dev.md`). The app never imports it.

`docs/archive/` holds early drafts, git-ignored and local only. Use it as reference at most; never treat it as a spec.

## Hard rules
- Never loosen acceptance criteria, delete or weaken tests, or change CI checks to make a failure pass. Propose the change and its impact instead.
- Layers: `domain/` must not depend on `sqlx` or `axum`. Never use another module's internal types or join across module tables.
- Security: the main listener (admin, overlays, templates, admin API) binds to `127.0.0.1` only. The optional console listener (paired OBS dock or browser) is a separate port with its own router, off by default, bound to `127.0.0.1`. The admin API requires the per-launch random token, delivered to the admin window over a capability-restricted IPC command and kept in memory only (never localStorage). The console listener never accepts the admin token and the main listener never reads cookies. Console access needs a per-device session cookie (`HttpOnly`, `SameSite=Strict`) obtained with a single-use, short-lived, attempt-limited pairing code shown in the admin window; the Host stores only its hash, outside the database and backups, and revocation takes effect immediately. The console allows only listed method and route pairs (default deny) and never settings, secrets, file import, data deletion or pairing management. State-changing console requests and WebSockets require an allowed `Origin`, and state-changing requests also require the `X-Toolkit-Console` header. Check the Host header and Origin; the admin window loads the Host URL, so there is no CORS on the API, WebSocket or `/admin` (only the build `assets/` directory and the template directory send `Access-Control-Allow-Origin: *`; see `docs/architecture.md`). The console has no CORS either and sends a strict CSP with `frame-ancestors 'none'`. "Dev" means the `tauri/custom-protocol` feature is off; only `tauri build` turns it on for distributable builds, so never ship a binary built without it. Overlay routes are read-only and never get OAuth tokens or admin API access. The console listener serves no overlay or template routes. Never render user templates or overlays directly in the admin window; previews go in an iframe with `sandbox="allow-scripts"` only and receive data via `postMessage`. `/admin` sends a strict CSP, and the admin window may only navigate to `/admin` paths. Escape all viewer input. Store tokens only in Windows Credential Manager, wrap them in `SecretString`, and never put them in logs, plain files or backups. Pairing codes stay in memory; console session values never go into localStorage, URLs, logs or backups.
- Simulated events (`source=simulation`) never go into real business records (redemption records, check-in records).
- No silent data loss. Back up the database before running migrations.
- Licenses: the project is MIT. Never add a GPL, LGPL or AGPL dependency; new Rust dependencies must pass `cargo deny check`, and frontend dependencies must be checked with `pnpm licenses list`. Bundled assets need a redistributable license recorded in `assets/CREDITS.md`.
- The repo is public. Never commit secrets, tokens or personal data. Twitch auth uses the Device Code Flow, so there is no client secret; each user registers their own Twitch app and stores the Client ID in settings, so never hard-code one.

## Conventions
- Docs: `README.md` and everything under `docs/` (except `docs/archive/` and `docs/en/`) are written in Traditional Chinese (`zh-TW`), which is authoritative. Each has an English translation at the matching path under `docs/en/` (`docs/<path>` maps to `docs/en/<path>`, `README.md` to `docs/en/README.md`). This file is English only.
- Write Chinese only while working. Before committing docs, create or update each translation under `docs/en/`, set its `source-sha256` header, have the user review it, and run `node scripts/check-translations.mjs` (details in `docs/dev.md`).
- Code identifiers, comments, API/DB fields and error codes: English.
- Commits: English Conventional Commits, e.g. `feat(checkin): add daily check-in rule`.
- Branches and PRs: work on a branch, open a PR, rebase-merge into `main` (`gh pr merge <n> --rebase`) after CI passes; the repo allows only rebase-merge, so `main` stays linear.
  - Exactly one Conventional Commit per issue, always. Squash an issue's work locally before pushing (no fixup or review commits left in the PR): `git reset --soft`, or `git commit --fixup` then `GIT_SEQUENCE_EDITOR=: git rebase -i --autosquash` (interactive rebase is not available).
  - An issue must fit in one commit. A broad issue becomes a parent issue with GitHub sub-issues: each sub-issue is one commit, the parent gets none and closes when all sub-issues are done. If an issue turns out too big while working on it, stop and propose the split instead of growing the commit.
  - One PR may hold several independent issues from the same stage, one commit each; the PR body lists `Closes #…` for each. Issues that touch the same files go in sequence on the same branch, never in parallel.
  - Keep the branch current with `git rebase origin/main` and `git push --force-with-lease` (own branch only); never merge `main` into it, since merge commits break rebase-merge.
- Backlog lives in GitHub Issues, not in docs.
- When behavior, layer rules or tech choices change, update the matching doc (see `docs/dev.md`).
