<!-- source: README.md source-sha256: a117a45835e0be7d9de497990e6f2a12c5e93849a5fed8cb88d98eda748b1b5d -->
[繁體中文](../../README.md) | **English**

# Streamer Toolkit

A local-first Twitch streaming toolkit. It provides a customizable OBS chat overlay and event alerts, song requests, a chat bot, channel point redemptions, check-ins, sound effects and background music, and scene and mode switching, without relying on third-party hosted services.

**Principle: feature-first, fast iteration.** Build one small feature at a time, then try it on a real stream.

**Status:** the features above all work; the remaining screens of the prototype (such as editing overlay templates, and live captions) are still being added, and there is no stable release yet (see [scope](scope.md)).

**Stack:** Rust + Axum, Tauri 2 + Vue 3 + TypeScript, SQLite + SQLx.

## How to run
Once the first stable release is out, download the portable zip from GitHub Releases, extract it and run `Streamer Toolkit.exe`; the SmartScreen and "Unblock" steps are in the zip's `使用說明.txt`. To build from source and develop, see [dev](dev.md).

## Documents
Only these are maintained: the four documents below, complex-module specs `docs/modules/<module>.md`, cross-module designs `docs/design/<feature>.md`, and [AGENTS.md](../../AGENTS.md) for AI coding agents. Traditional Chinese is authoritative; English versions live under `docs/en/`.

- [docs/scope.md](scope.md): what to build, when it counts as done, what not to build.
- [docs/architecture.md](architecture.md): DDD + Clean Architecture layers, module rules, complex vs thin modules.
- [docs/decisions.md](decisions.md): tech choices and when each is adopted.
- [docs/dev.md](dev.md): environment, testing baseline, hard rules for security and data.

`docs/archive/` holds early planning drafts kept only on the local machine (not under version control), for reference only; they are not a spec. To-dos and ideas live in GitHub Issues. AI coding agents should read [AGENTS.md](../../AGENTS.md) first.

## License
MIT (see [LICENSE](../../LICENSE)).
