# Project status

> Living document. Every session reads it first and updates it in the same PR as the work it describes.
> Milestones are defined in [PLAN.md §4](PLAN.md).

Last updated: 2026-12-27

## Where we are

**M0 (tooling): done. M1 (functional spec): done, SPEC v2 approved. M2 (domain): done.** **M3 (local Android app): in progress** — store, UniFFI facade, SDK/NDK and Compose shell done; first on-device run done (Pixel 9a); only branding (owner) is left. **M5 (backend + sync): in progress** — sync model (ADR 0004), store op log (ADR 0005) and sync API (ADR 0006), server, invites, core sync client and Android share/join done; only a two-real-device check is left.

### Done
- WSL2 Ubuntu 24.04 environment (`scripts/setup-ubuntu.sh`): Rust stable + Android targets, cargo-nextest/deny/llvm-cov/ndk/bloat, Node 24 (nvm), OpenJDK 21, adb, gh.
- Repo scaffold: Cargo workspace, strict lints, CI (fmt, clippy, nextest + coverage, cargo-deny, no-binaries/secrets guard), Dependabot, ADR 0001.
- `dibill-domain`: `split_weighted` (largest remainder, deterministic), `balances`, `settle_up` (greedy), with unit and property tests.
- `dibill-domain`: ISO 4217 `Currency` + decimal FX (`convert`, `convert_items`, ADR 0002), line-item expenses, transfers in balances, criterion baseline ([BENCHMARKS.md](BENCHMARKS.md)).
- Claude project skills: `.claude/skills/add-feature` (the path a change takes through the layers, with the sync-compatibility traps) and `.claude/skills/device-check` (Pixel over adb: install, screenshots, Spanish/dark mode, receipt scan). ([#135](https://github.com/carlosbelop/DiBillSion/issues/135))

The road to production (accounts, editing and history, security, legal review, store betas) is in [TODO.md](TODO.md).

## Next sessions (from 2026-10-31), in order — see PLAN §4.2

1. ~~**P0 public-repo prep**~~ done (current files cleaned, history kept; issue/PR texts edited). The owner switches the repo to public.
2. **M4 iOS → TestFlight**: app and CI done (#72, #74); TestFlight uploads work (#78), testers pending (see *Needs the owner*). Then simulator screenshots in CI and parity items.
3. ~~**B1 Pi**~~ superseded (2026-11): production runs on a Hetzner VPS with Caddy and `api.dibillsion.com` (#105); B2 Android beta build done (#113). The Pi's old stack may still start if the Pi is switched on: `docker compose down` in `~/dibillsion` there when it's reachable.
4. **M7 receipts**: done and live on the VPS (Claude Haiku 5.5, chosen by the owner). Next: more real receipts in the eval set.
5. **Tester feedback rounds** (2026-11-10 onwards, below), then iOS Universal Links check, server hardening, iOS parity, receipt photo cleanup.

## Backlog (in order)

Mark items `[x]` when merged and link the PR.

### M1: Functional spec
- [x] **Write `docs/SPEC.md`**: features, flows, data model, calculation rules with worked examples. v2 approved by the owner on 2026-10-25 (M1 exit criterion met).

### M2: Domain (`dibill-domain`)
- [x] Currency type (ISO 4217 code + minor-unit exponent) and FX conversion with `rust_decimal`, with explicit rounding rules and tests. ([#11](https://github.com/carlosbelop/DiBillSion/pull/11), ADR 0002)
- [x] Line-item model: `ExpenseItem` + `ItemShare`. A manual expense is one item; receipts are many. Balances computed per item. ([#13](https://github.com/carlosbelop/DiBillSion/pull/13))
- [x] Transfers (reimbursements) included in balances. ([#15](https://github.com/carlosbelop/DiBillSion/pull/15))
- [x] `criterion` benchmarks for split, balances and settle-up (1k members, 100k expenses). ([#17](https://github.com/carlosbelop/DiBillSion/pull/17), baseline in [BENCHMARKS.md](BENCHMARKS.md))
- [x] Convert multi-item expenses once and allocate across items ([#19](https://github.com/carlosbelop/DiBillSion/pull/19)).
- [x] Refine `docs/SPEC.md` calculation rules with worked examples from the tests (in the SPEC PR).
- [x] Transaction kinds from SPEC §1: income (signs flip) alongside expense and transfer. ([#23](https://github.com/carlosbelop/DiBillSion/pull/23))
- [x] Split modes from SPEC §4: exact amounts per member and mixed (fixed amounts + parts for the rest), with validation that amounts add up. ([#25](https://github.com/carlosbelop/DiBillSion/pull/25))
- [x] Member status (active/inactive): inactive members excluded from new splits, kept in balances. ([#27](https://github.com/carlosbelop/DiBillSion/pull/27))

### M3: Local-only Android app
- [x] `dibill-store`: SQLite (rusqlite bundled + migrations), WAL, repository API. ([#29](https://github.com/carlosbelop/DiBillSion/pull/29), ADR 0003)
- [x] `dibill-core`: UniFFI facade, Kotlin bindings generation (`scripts/gen-bindings.sh`). ([#31](https://github.com/carlosbelop/DiBillSion/pull/31)) Synchronous for now; the apps call it off the UI thread. Async can come with sync (M5).
- [x] Android SDK + NDK in WSL via command-line tools (`scripts/setup-ubuntu.sh`: platform 37, build-tools 37, NDK r29). Licenses accepted with the owner's approval (2026-10-25). ([#35](https://github.com/carlosbelop/DiBillSion/pull/35))
- [x] Compose shell: groups, members, expenses, balances, settle-up. Offline only. ([#37](https://github.com/carlosbelop/DiBillSion/pull/37)) Builds and passes JVM tests (including a smoke test through the real core); **not yet run on a device**.
- [x] CI job: `cargo ndk` build + Gradle assemble + unit tests, debug APK uploaded as an artifact (same PR).
- [x] Run the app on the Pixel: all core flows worked; fixes for what showed up in [#39](https://github.com/carlosbelop/DiBillSion/pull/39) (localized errors, confirmations, converted amounts). #39 re-checked on the device: confirmations, Spanish errors and wording all work.
- [ ] Finalize `applicationId` (currently placeholder `com.dibillsion.app`) and app icon before M8 (branding: owner). The owner decided on 2026-10-30 to keep the name DiBillSion and the current icon for now; they will change them later.
- [x] UI redesign with our own visual identity (teal/amber palette, avatars, grouped expense list, balance bars, full-screen editors, live exact shares from the core via `preview_split`). Designed from the SPEC flows. ([#50](https://github.com/carlosbelop/DiBillSion/pull/50))
- [x] Owner feedback on the redesign: "who am I" per group (device-local, schema v3 `group_prefs`, not synced), my balance and my payments at the top of Balances and on the group cards, payer defaults to me; swipeable tabs, pull-to-refresh, list and screen animations, an elastic bottom edge that works on short lists; centered title; a tint per group. ([#52](https://github.com/carlosbelop/DiBillSion/pull/52))

### M5: Backend + sync + invite links
Exit criterion: two devices converge after offline edits. Design: [ADR 0004](adr/0004-sync-model.md), [ADR 0005](adr/0005-store-op-log.md), [ADR 0006](adr/0006-sync-api.md).
- [x] Sync model: `dibill-sync` (op ids, Lamport clock, LWW registers per field, permanent tombstones, in-memory reference replica, convergence property tests) + ADR 0004. ([#46](https://github.com/carlosbelop/DiBillSion/pull/46))
- [x] Op log in `dibill-store` (schema v2, [ADR 0005](adr/0005-store-op-log.md)): every write records ops and rows are rebuilt from them; remote ops in any order; pending/pushed bookkeeping; backfill of existing installs. Property test: three stores converge and match the reference replica. ([#48](https://github.com/carlosbelop/DiBillSion/pull/48))
- [x] Sync API and wire format ([ADR 0006](adr/0006-sync-api.md)): JSON over HTTPS under `/v1`, anonymous device tokens, per-group sequence cursor for pull, envelope-only checks on the server, invite codes. Wire types in `dibill-proto`, conversions from the store's `SyncOp`. ([#54](https://github.com/carlosbelop/DiBillSion/pull/54))
- [x] `dibill-server` skeleton: axum + PostgreSQL (`tokio-postgres` + `deadpool`, embedded migrations; `sqlx` clashes with `rusqlite`'s SQLite, see ADR 0006 addendum), `/health`, op push/pull relay with per-group sequence, JSON errors; integration tests against a PostgreSQL 17 service in CI (skipped locally without `DATABASE_URL`). ([#56](https://github.com/carlosbelop/DiBillSion/pull/56))
- [x] Auth: anonymous device tokens (`POST /v1/devices`, SHA-256 hash stored, bearer auth), group membership checks (same PR). Sign-in comes later.
- [x] Invite links on the server: owner gets/turns off/regenerates the group's code, `POST /v1/invites/{code}/join`; claiming a member is the device-local "who am I". End-to-end test: two real stores share a group through the server, edit offline on both sides and converge. ([#58](https://github.com/carlosbelop/DiBillSion/pull/58))
- [x] Sync client in `dibill-core` ([ADR 0007](adr/0007-sync-client-transport.md)): protocol in Rust, raw HTTP through an `HttpTransport` callback the app implements (system TLS); `share_group`, `invite_code`, `turn_off_invite`, `join_group`, `sync`; store schema v4 (token, per-group cursor); `Offline`/`Server` errors. Tested against an in-memory fake server. ([#60](https://github.com/carlosbelop/DiBillSion/pull/60))
- [x] Android: `HttpURLConnection` transport, server URL per build type (debug `http://127.0.0.1:8080` via `adb reverse`, cleartext only to localhost in debug; release empty until hosting), "Invitar" (shares the group, then the share sheet with the link and code), turn the link off, "Unirse" with a pasted link/code or a `dibillsion://join/<code>` link, sync on open, pull-to-refresh and after every edit (background, quiet when offline), "Compartido" on cards and header. Checked on the Pixel against a local server, with a second device simulated over HTTP. ([#62](https://github.com/carlosbelop/DiBillSion/pull/62))
- [ ] Two real devices converging (Pixel + emulator or a second phone) against the local server. The phone ↔ server ↔ second device path already works with the second device simulated over HTTP (PR #62), and two real stores converge through the real server in CI (PR #58).

### Friends beta (PLAN §4.1: B1, B2)
- [x] Deploy kit ([deploy/](../deploy/README.md)): cross-compiled amd64/arm64 image (distroless, non-root), `compose.yaml` with PostgreSQL 17 + nightly `pg_dump` (14 days), `deploy.sh` (build here, ship over SSH, wait for `/health`), HTTPS via Tailscale Funnel or Cloudflare Tunnel, restore guide; server stops cleanly on SIGTERM; CI builds and boots the image. ([#66](https://github.com/carlosbelop/DiBillSion/pull/66))
- [ ] Server hardening for the public internet: rate limits (device registration per IP, pushes per device), request logging without bodies, CORS off, metrics/health.
- [x] Deployed on the owner's Raspberry Pi (2026-10-31): Pi 4, Debian 13 arm64, Docker 29, SD card; stack in `~/dibillsion` (server + PostgreSQL 17 + nightly backups), `.env` with a random DB password and receipt scanning (Claude Haiku 5.5, 20 scans/phone/day, 500/month). Deployed from WSL with `DIBILL_BUILD=zig deploy/deploy.sh` (no local Docker). ([#100](https://github.com/carlosbelop/DiBillSion/pull/100))
- [x] HTTPS with Tailscale Funnel (2026-10-31): public `https://<pi>.<tailnet>.ts.net` (Let's Encrypt), nothing opened on the router; Docker, tailscaled and Funnel come back after a reboot. The address is kept out of the public repo: GitHub variable `SYNC_URL` (iOS/TestFlight) and Gradle properties `dibill.syncUrl` (release) / `dibill.debugSyncUrl` (debug) in the owner's `~/.gradle/gradle.properties`. Checked from the Pixel through the public address: device registration, sharing + invite, and a receipt scan with Claude Haiku (14 s, ~$0.001). ([#102](https://github.com/carlosbelop/DiBillSion/pull/102))
- [x] A shared group the server doesn't have (here: "Prueba", shared with an earlier dev server) no longer breaks sync: it stops syncing and stays on the phone as a local group (apps say so once; inviting again re-uploads its whole history), a deleted shared group is forgotten once its deletion is pushed, and the other groups keep syncing (before, sync stopped at the first failing group). "Not found" outside joining no longer says the invite link is invalid. Checked on the Pixel. ([#107](https://github.com/carlosbelop/DiBillSion/pull/107), [#109](https://github.com/carlosbelop/DiBillSion/pull/109))
- [x] Off-site copy of the VPS backups (2026-11-10): daily to the owner's PC, `C:\Users\belop\DiBillSion-backups` (newest 30), through a Windows scheduled task (21:00 + log-on, catches up) running `deploy/pull-backups.sh` in WSL with a download-only key (`serve-backup.sh` forced command + `restrict`; shell, path tricks and port forwarding refused, checked). Copies verified byte-identical; a full dump lists 6 tables of data. ([#111](https://github.com/carlosbelop/DiBillSion/pull/111))
- [ ] Receipt photos: the 376 px test screenshot lost the year after JPEG re-encoding twice (2024 read as 2022/2025, right from the original). Consider sending small images as they are (or JPEG 95) and checking with real camera photos.
- [x] Android beta build (2026-11-10): release signed with the owner's key (`~/.config/dibillsion/android-release.jks`, RSA 4096, password in a 600 properties file next to it; never in git), read through `dibill.releaseSigning`; versionCode = commit count; dev build installs next to it as `com.dibillsion.app.dev` ("DiBillSion dev"); `scripts/android-release.sh` builds, verifies and exports `DiBillSion-0.1.N.apk`. Release APK: 9 MB, server `api.dibillsion.com`. Distribution: APK sideload from a shared file. ([#113](https://github.com/carlosbelop/DiBillSion/pull/113))
- [ ] Owner: back up the Android keystore and its properties file (password manager); losing them means testers must reinstall.

### M7a: VLM receipt evaluation (starts in parallel)
- [x] ADR 0008: any OpenAI-compatible provider (base URL + model + key), strict JSON Schema output (or `json_object`/prompt fallback), amounts as decimal strings parsed without floats, one repair retry when the items don't add up. ([#82](https://github.com/carlosbelop/DiBillSion/pull/82))
- [x] `dibill-receipt`: schema (tested against the Rust types), `parse_amount`, `check`, `normalize` (discounts folded into items, never negative, sum preserved: property test), the HTTP client (feature `http`) tested against a fake provider (same PR).
- [x] Evaluation set started: `eval/receipts/` with 5 receipts from the owner (ES supermarkets, ES/FR restaurants) and our ground truth; photos are in the repo (owner's decision, 2026-10-31). A test checks every ground truth parses and adds up. Grows as the owner adds photos (same PR).
- [x] `receipt-eval` harness: many models in one run, parse rate, exact totals, exact item lists, recall/precision, label similarity, merchant/date, retries, latency p50/p95, tokens, cost (reported by the provider or from `--model name@in,out` prices), markdown report (same PR).
- [x] Native Claude provider (Messages API, structured output) next to the OpenAI-compatible one: `RECEIPT_API=anthropic` on the server, `--api anthropic` in the harness (ADR 0008 addendum). ([#90](https://github.com/carlosbelop/DiBillSion/pull/90))
- [x] Run the eval on Claude models: the owner chose Claude Haiku 5.5 for production (2026-11). Still useful: more receipts in the set (aim: 30+).

### M7b: scanning in the app
- [x] Server: `POST /v1/receipts/scan` (base64 image → configured model → validated answer with one repair retry), provider key only on the server (`RECEIPT_*` env, off without it), per-device daily limit and global monthly cap counted in `receipt_scans` (no image stored), new error codes `receipts_disabled`, `limit_reached`, `unreadable`, `provider_failed`. Core `scan_receipt` normalizes into minor units of the group's currency. Deploy kit passes the settings ([deploy/README §4](../deploy/README.md)). ([#84](https://github.com/carlosbelop/DiBillSion/pull/84))
- [x] Android: scan button on the Expenses tab (camera through a `FileProvider` URI, no camera permission; or the photo picker), downscale to 1600 px JPEG on the phone, reading screen, review screen (title from the merchant, payer, date, currency + rate, editable/addable/deletable items with folded discounts shown, people per item with "everyone" by default and one tap to pick a single person, check against the printed total, per-person totals from the core, scans left), saved as one multi-item expense; errors per server code (en/es). Transport timeout now comes from the core per request (15 s sync, 150 s scan). Builds and passes JVM tests (`ReceiptDraftTest`); **not yet tried on the phone** (it was locked). ([#86](https://github.com/carlosbelop/DiBillSion/pull/86))

### Tester feedback (owner, 2026-11-10)
- [x] Quick fixes: iOS action bar always shown (was a bottom toolbar that didn't appear in a just-created group) and an explanation when the group has nobody yet; equal description/amount field sizes; Android description above the amount and icons on every menu option. ([#115](https://github.com/carlosbelop/DiBillSion/pull/115))
- [x] Clickable https invite links: `https://<site>/join/<code>` returned by the server with each invite (`Invite.link`, core `invite`), a join page (es/en, code + how to get the app, nothing about the group), `apple-app-site-association` and `assetlinks.json` so the installed apps open them (iOS Associated Domains turned on by `asc.py ensure-capability`, Android App Links filter). Live since 2026-11-11 on `https://dibillsion.com` (DNS `A @` DNS-only, Caddy serves both names, iOS app id `4P8A7B4ND4.com.dibillsion.app`, Android release signing SHA-256): Android App Links verified on the Pixel and a `dibillsion.com/join/…` link opened the app; iOS needs build 26+ (Associated Domains turned on by CI) and Apple fetching the file. ([#117](https://github.com/carlosbelop/DiBillSion/pull/117))
- [x] Receipt photo kept with the expense ([ADR 0010](adr/0010-receipt-photos.md)): the scanned JPEG is attached on save (transaction field `attachment`, store schema v5 `attachments`), uploaded on sync before the ops, stored on the server for the group's members, downloaded once by the other phones; expense detail shows a thumbnail that opens full screen with pinch-to-zoom (both). ([#119](https://github.com/carlosbelop/DiBillSion/pull/119))
- [x] iOS: each item shows who shares it in one line ("Ana, Bea +2") and opens a checklist with Everyone (receipt review and expense detail). ([#121](https://github.com/carlosbelop/DiBillSion/pull/121))
- [x] Android: split an expense equally, by parts, by percentage (hundredths, reduced to lowest parts) or by exact amounts, with live exact shares and what's left to assign; split a receipt item equally, by parts or by percentage from the expense detail (core `set_item_parts`, synced per person). Checked on the Pixel: 50/30/20 % of 60 € → 30/18/12; item re-split 5/3/1 → 33,33/20,00/6,67. ([#123](https://github.com/carlosbelop/DiBillSion/pull/123))

### Tester feedback (owner, 2026-11-15)
- [x] Android: the receipt review splits each item equally, by parts or by percentage right away (before, only after saving and reopening the expense), and "Split every item" sets one split for the whole receipt that every item takes; each item can still be changed afterwards (also in the expense detail, for items split by parts). ([#130](https://github.com/carlosbelop/DiBillSion/pull/130))
- [x] iOS parity with Android: new expenses split equally, by parts, by percentage or by exact amounts (live exact shares, what's left to assign); *Split…* per item and *Split every item…* in the expense detail (core `set_item_parts`) and in the receipt review, same rules as Android. Split logic in `Split.swift` (tested on Linux like `ReceiptDraft`). ([#131](https://github.com/carlosbelop/DiBillSion/pull/131))

### Accounts (owner, 2026-12-27; steps in [TODO.md](TODO.md) A, design in [ADR 0011](adr/0011-accounts.md))
- [x] Minimum client version ([ADR 0012](adr/0012-minimum-client.md)): the apps send `X-DiBill-Client`, the server turns away versions below `DIBILL_MIN_CLIENT` (default: none) with `update_required`, and both apps show an "update the app" notice while everything stays usable and queued on the phone. ([#151](https://github.com/carlosbelop/DiBillSion/issues/151))
- [x] Server sign-in with an emailed 6-digit code (ADR 0011 and its addendum): `POST /v1/auth/code`, `/verify`, `/sign-out`, `/sign-out-everywhere`; codes last 10 minutes, work once and die after 5 wrong guesses; limits per email, per IP and for the whole server; review account for the stores. Off unless `AUTH_MAIL` is set, and the only sender so far writes to the log (development). No app uses it yet. ([#154](https://github.com/carlosbelop/DiBillSion/issues/154))
- [x] Server: groups belong to accounts (ADR 0011, second addendum). Signing in moves the phone's memberships and owned groups to the account, so every phone on it has them; `GET /v1/groups` lists them for a new phone; "who am I" claims show which names somebody already chose, without saying who. Phones that haven't signed in work as before. ([#156](https://github.com/carlosbelop/DiBillSion/issues/156))
- [x] Emails through Scaleway Transactional Email (France, [ADR 0013](adr/0013-email-provider.md)): sender for its HTTPS API, code in the body and not in the subject. Tested against a stand-in; not yet with a real account. ([#158](https://github.com/carlosbelop/DiBillSion/issues/158))
- [ ] Next: sign-in, all-groups sync and claims in the core (TODO A5). Before testers can use it: the Scaleway account (below).

### Owner request (2026-11-23)
- [x] "My summary" tab on both apps, where the People tab was: what I've spent (my share of every expense, base currency) and my % of the group's spending, then *Expenses I paid* and *Expenses I'm in*, each opening the expense; a receipt is one row with "you're in some/every item". People moved to the group menu (⋯) as *Participants*. Numbers from the new core call `my_summary` (domain `member_share`, `basis_points`; SPEC v2.2). Android checked on the Pixel (summary, opening an expense and coming back to the same tab, Participants); iOS SwiftUI checked by the macOS CI only. ([#140](https://github.com/carlosbelop/DiBillSion/pull/140))

### M7c: receipt detail (owner request, 2026-10-31)
- [x] Item membership synced per (item, member) so people can join or leave receipt items after saving and concurrent changes all survive ([ADR 0009](adr/0009-item-membership-ops.md)); store `set_item_share`, core `set_item_member`. ([#92](https://github.com/carlosbelop/DiBillSion/pull/92))
- [x] Android: tap an expense or income → detail (amount, payer, date, item count), every item with its people as chips (tap to add or remove; the last person can't leave, inactive people can only leave, exact-amount items are read-only), what each person pays per item and in total, delete. Builds and passes JVM tests; not yet tried on the phone (locked). ([#94](https://github.com/carlosbelop/DiBillSion/pull/94))
- [x] iOS: same, as a sheet from the expense list (items with people chips, per-person totals, delete). ([#96](https://github.com/carlosbelop/DiBillSion/pull/96))
- [x] Tried on the Pixel (2026-10-31) against a local server with Claude Haiku: scan from the photo picker → review (items add up, 22,35 €) → one expense → detail → remove someone from an item → per-person totals add up. Fixes from that run: the device registers again when the server no longer knows its token (it was stuck on `unauthorized` with a token from an earlier dev database); the last person on an item stays shown as selected. Haiku misread the year once on the 376 px test screenshot (the eval on the same image reads it right); real photos are larger, and the date can be fixed in the review. ([#98](https://github.com/carlosbelop/DiBillSion/pull/98))
- [ ] Try it on both phones once the Pi is up (scan → save → each flatmate adjusts their items).

### M4: iOS (no Mac needed for building)
- [x] XCFramework + Swift bindings (`scripts/build-xcframework.sh`), SwiftUI app for the flat use case (XcodeGen, iOS 17+): groups, people, add expense with an equal split and live exact shares, balances with "you owe / you are owed" and settle, invite (share sheet) and join (link, code or `dibillsion://join/<code>`), who am I, pull-to-refresh and background sync over `URLSession`, English + Spanish. macOS CI workflow (`ios.yml`): build + unit tests on the simulator; while the repo is private it only runs with the `macos` PR label or manual dispatch. ([#72](https://github.com/carlosbelop/DiBillSion/pull/72))
- [x] Receipt scanning on iOS, same flow as Android: scan button next to *Add expense* (camera with a usage text in en/es, or `PhotosPicker`), 1600 px JPEG, reading screen, review (title, payer, date, currency + rate, editable items, people per item, total check, per-person totals, scans left), one multi-item expense; transport honours the core's per-request timeout. Non-UI Swift checked on Linux (`ReceiptDraftTests`), UI on macOS CI. ([#88](https://github.com/carlosbelop/DiBillSion/pull/88))
- [ ] Simulator screenshots as CI artifacts. Unequal splits and item splits now match Android (#131); neither app edits saved expenses or adds income yet.
- [x] Signing + TestFlight upload from CI (`testflight.yml`, automatic signing with the App Store Connect API key, internal testing only; unsigned device archive on PRs). ([#74](https://github.com/carlosbelop/DiBillSion/pull/74))
- [x] First TestFlight upload (2026-10-31, build 13; no sync server yet). Signing: each run makes a throwaway Apple Distribution certificate + App Store profile through the API (`scripts/asc.py`), signs manually, uploads, then revokes/deletes them; Xcode 26 runners (`macos-26`), required by App Store Connect. ([#78](https://github.com/carlosbelop/DiBillSion/pull/78))
- [ ] Flatmates installed it from TestFlight: one friend is an internal tester (build 26); add the rest when they want it.

### Later
M6 polish · M8 store release. See PLAN §4.

## Dev server (local)

```bash
docker run -d --name dibillsion-pg -e POSTGRES_PASSWORD=dibill -p 127.0.0.1:55432:5432 postgres:17
docker exec dibillsion-pg psql -U postgres -c "CREATE DATABASE dibill"
DATABASE_URL=postgres://postgres:dibill@127.0.0.1:55432/dibill cargo run -p dibill-server
#   add AUTH_MAIL=log AUTH_SECRET=$(openssl rand -hex 32) to sign in: the codes appear in its log
adb reverse tcp:8080 tcp:8080   # the debug app talks to http://127.0.0.1:8080
```
Server tests locally: `DATABASE_URL=postgres://postgres:dibill@127.0.0.1:55432/postgres cargo nextest run -p dibill-server`.
Without Docker (WSL without Docker Desktop): PostgreSQL 16 binaries unpacked from the Ubuntu packages
(`apt-get download postgresql-16 postgresql-client-16 libpq5`, `dpkg -x` into
`~/.local/share/dibillsion-tools/pg/root`), cluster in `~/.local/share/dibillsion-tools/pg/data` (same
port and password): `LD_LIBRARY_PATH=$P/root/usr/lib/x86_64-linux-gnu $P/root/usr/lib/postgresql/16/bin/pg_ctl -D $P/data -o "-p 55432 -k /tmp -c listen_addresses=127.0.0.1" -l $P/log start`.
The dev password is local-only; never reuse it for a hosted database.

## Known issues and tech debt
- Remote Control (and mobile push) is disabled by the owner's organization policy, so escalations go in the session's final message and in this file.
- WSL appends the Windows `PATH`, which includes Windows Node. Always make sure nvm's Node comes first (`source ~/.nvm/nvm.sh`).
- Since the repo is public (2026-10-31) the `Protect main` ruleset is enforced: PR only, squash only, required checks (Rust, Dependencies, No binaries / secrets), verified signatures, linear history.
- `ReceiptDraft` (receipt review state) is written twice, in Kotlin and Swift, with mirrored tests; candidate to move into the Rust core so the platforms can't drift.
- No Kotlin or Swift linter (ktlint/detekt, SwiftLint/swift-format) yet; only Rust is linted.

## Needs the owner (open requests)
- **Email provider account** (needed before testers can sign in): Scaleway account, DNS records and API key, steps in [deploy/README §5](../deploy/README.md).
- **TestFlight testers**: one friend is an internal tester; add the other flatmates the same way when they want it ([ios/README.md § TestFlight](../ios/README.md#testflight), step 5).
- **Raspberry Pi** (retired): if you switch it on, tell me so I can stop its old stack (`docker compose down` in `~/dibillsion`), or run that yourself.
- **Android keystore backup**: put `~/.config/dibillsion/android-release.jks` and its `.properties` file in a password manager.
- **Store release**: store accounts, a privacy policy (receipt photos are stored on the server) and Play Console if we go beyond APK sideloading.
- **Domain / name**: autosplit.com is registered (since 2003, renewed to 2027; no website). Free alternatives checked on 2026-10-30: autosplit.app, getautosplit.com, autosplitapp.com, dibillsion.com, dibillsion.app. Using "AutoSplit" would also be a rename (branding), and the name is used by an existing open-source speedrunning tool: worth a trademark check.
- **App name, `applicationId` and icon** (needed before M8): keeping DiBillSion and the current icon for now (owner, 2026-10-30); tell me when you have the final ones.
- **UI direction:** the redesign is original (hard rule 1). Point out on the phone what you'd like different and I'll iterate.
- **Second device (optional)**: an Android emulator (Android Studio on Windows) or a second phone with USB/wireless debugging, for the two-real-device check.

