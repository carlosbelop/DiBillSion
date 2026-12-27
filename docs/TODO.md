# TODO: from beta to production

> What's left before DiBillSion can go live in the stores. [STATUS.md](STATUS.md) tracks
> day-to-day progress and the detailed backlog; this list is the bigger picture and its order.
> Items marked **(owner)** need a decision, money, an account or a physical action from the
> owner (CLAUDE.md, "Autonomy"). Items marked *added* weren't on the owner's first list.
> Tick items when done and link the PR or issue.

Order: **A → B → C** can go in parallel with **D**; **E (legal) must be done before F (stores)**.

## A. Accounts (owner's item 3; needed by B)

Today a device is anonymous: the server only knows a random device token (ADR 0006) and "who am
I" is a per-device, unsynced choice. To know *who* edited something across devices, people need
accounts.

Decided by the owner on 2026-12-27 (design in [ADR 0011](adr/0011-accounts.md), behaviour in SPEC
v3): email + one-time code, account required, offline use after signing in, "who am I" stays.

In order:
- [x] **A1. Minimum client version** on the server and an "update the app" notice (was in G). Goes
      first: older apps silently drop what they don't know.
      ([ADR 0012](adr/0012-minimum-client.md), #151)
- [x] **A2. Server: sign-in.** `users` and codes tables, `POST /auth/code` and `/auth/verify`, code
      expiry and attempts, limits per email and per IP, sign out here and everywhere, a mail
      interface with a development sender, the review account. (#154)
- [x] **A3. Server: groups belong to accounts.** Move memberships and ownership when a device signs
      in; list my groups; claims ("who am I") with the names already chosen. (#156)
- [ ] **A4. Email provider:** Scaleway Transactional Email ([ADR 0013](adr/0013-email-provider.md)).
      - [x] Chosen, sender written, setup steps in [deploy/README §5](../deploy/README.md). (#158)
      - [ ] **(owner)** Scaleway account, `mail.dibillsion.com` verified, DNS records in Cloudflare,
            API key in the server's `.env`. Doesn't block A5; blocks releasing sign-in to testers.
      - [ ] Deploy, and check that codes reach Gmail, Outlook and iCloud, and not the spam folder.
- [ ] **A5. Core.** Sign in/out, upload every group, download the account's groups on a new phone,
      send and read claims, last-synced time.
- [ ] **A6. Android**, then **A7. iOS** (en + es): sign-in screens; asking existing testers for
      their email without touching their groups; offline banner with the last sync; names already
      chosen in the "who am I" picker; account screen (email, sign out, sign out everywhere).
- [ ] **A8. Delete my account** in the app (both stores require it): separates the account from
      its person in each group and leaves the expenses alone.
- [ ] **A9. Data export** (GDPR access and portability): CSV or JSON of my groups.
- [ ] **A10.** Require an account on the server once every tester has one.
- [ ] Later: change my email; Sign in with Apple and Google (offering Google means offering
      Apple or an equivalent too); passkeys.

## B. Editing and history

- [ ] **Edit expenses at any moment, by any member** (owner's item 1). Today neither app edits
      a saved expense, only item shares. Every field: title, amount, payer, date, currency and
      rate, items, split. The sync model already supports this: the whole transaction is one
      `Body` field, last writer wins (ADR 0004/0005). Also editing incomes and transfers.
- [ ] **(owner)** Decide whether anyone can also delete any expense, or only its creator.
      SPEC §5 already asks for confirmation on destructive actions.
- [ ] **History of every addition, change and deletion** (owner's item 2). The op log already
      stores every change on every device and on the server (who: device; when: Lamport clock
      and time; what: field and value). So the history mostly needs:
      - [ ] attributing each op to an account or member, not just a device (needs A);
      - [ ] ADR: where history lives and how long it's kept (device op log, server op table, or
            both) and whether it can be pruned (op log compaction would lose it);
      - [ ] a readable "what changed" (before → after) per expense, and a group activity feed;
      - [ ] *added*: undoing a deletion from the history (tombstones keep the data).
- [ ] *added*: concurrent-edit behaviour. Two people editing the same expense offline: the last
      writer wins for the whole body. Decide whether the history must show the overwritten
      version (it can: the losing op is still in the log).

## C. Group screen

- [ ] **"Who am I" / "Cambiar quién soy" placement** (owner's item 5). Proposal: move it into
      the *Participantes* screen (reached from the ⋯ menu since the "Mi Resumen" work), as a
      "This is me" action on a person's row, plus a short entry in the ⋯ menu that opens it.
      The names already chosen by others are marked there too (A6/A7).

## D. Server security (owner's item 4)

Already in place on the Hetzner VPS (`deploy/README.md`): SSH with keys only and no root login,
`ufw` allowing only SSH/80/443, HTTPS through Caddy, unattended security upgrades, nightly
PostgreSQL dumps with an off-site copy, device tokens stored as SHA-256 hashes, PostgreSQL not
exposed to the internet.

Proposed, to research and decide in an ADR:
- [ ] Hetzner Cloud Firewall in front of the VPS (a second layer if `ufw` is misconfigured);
      restrict SSH to known IPs or put it behind Tailscale.
- [ ] `fail2ban` (or equivalent) for SSH; rate limits in the server: device registration per IP,
      pushes per device, logins per account and IP (STATUS: "Server hardening").
- [ ] **Before accounts go live** (the server will hold emails). Encryption at rest: encrypt backups (`age` or `gpg`) before they leave the server and on
      the Windows PC; decide on an encrypted volume for the database. Receipt photos are personal
      data stored on the server.
- [ ] Encryption in transit is done (TLS). Add HSTS and security headers in Caddy.
- [ ] Secrets: keep `.env` out of git (done), rotate the database password and the VLM API key,
      document who holds which key.
- [ ] Request logging without bodies or tokens; alerts on errors, disk space and failed
      backups; uptime check.
- [ ] Restore drill: restore a backup into a scratch database every few months.
- [ ] Data retention: delete receipt photos after N days or when the expense is deleted
      (STATUS: "receipt photo cleanup"); delete devices unused for a long time.
- [ ] Dependency and container updates: Dependabot and `cargo deny` are on; add image
      rebuilds for base-image security fixes.
- [ ] *added*: an external security review or penetration test before production, or at least
      a self-review against the OWASP API Security Top 10.

## E. Legal and professional review (owner's item 7; before F)

- [ ] **(owner)** Talk to a lawyer or data-protection adviser (Spain/EU). Questions to bring:
  - GDPR / LOPDGDD: who is the data controller, legal basis, privacy policy, records of
    processing, whether a data protection officer or an impact assessment is needed;
  - processors and international transfers: Hetzner (hosting; confirm the server's location) and the receipt AI provider
    (Anthropic, US): data processing agreements, transfer safeguards, what the receipt photos
    contain;
  - terms of use and liability (the app calculates who owes whom but moves no money); confirm
    it isn't a regulated payment service;
  - account deletion: we keep the person's name and expenses in the group (the other members'
    shared accounts); is that acceptable for an erasure request?
  - emails: legal basis, retention, and the agreement with the email provider (Scaleway, France),
    which keeps recipients' addresses in its delivery log while our domain is active;
  - minimum age; cookie or tracking rules for the website `dibillsion.com`;
  - name and trademark: check "DiBillSion" (or the final name) before publishing;
  - if it will ever earn money: tax, invoicing and the stores' payment rules;
  - open-source licences of dependencies (`cargo deny` checks them; the stores need an
    attribution screen).
- [ ] Write the privacy policy and terms with that advice, host them on `dibillsion.com`, link
      them in the apps and the store listings.

## F. Store betas (owner's item 6)

- [ ] **(owner)** Final app name, icon and Android `applicationId`. **The `applicationId`
      can't change after the first Play upload**, so decide before F.
- [ ] Apple: TestFlight already works for internal testers. External testing (anyone with a
      link) needs Beta App Review, the privacy labels and a privacy policy URL.
- [ ] Google Play **(owner: Play Console, one-time US$25, identity verification)**: upload the
      signed bundle (AAB) to internal testing. New personal accounts must run a closed test
      with at least 12 testers for 14 days before production access.
- [ ] Give both stores' reviewers the review account (A2), and explain to Apple why the app needs
      an account.
- [ ] Store listings in en + es: description, screenshots (*added*: generate them in CI), Play
      Data safety form, Apple privacy nutrition labels (declare that receipt images go to a
      cloud AI).
- [ ] Production release once testers' feedback is in (M8).

## G. Quality before production (*added*)

- [ ] Check sync with two real devices (M5 exit criterion; needs a second phone or an
      emulator **(owner)**).
- [ ] Check iOS Universal Links for invites.
- [ ] Crash reporting that respects privacy (no third-party SDK that collects personal data),
      or at least a way for testers to send logs.
- [ ] Move `ReceiptDraft` (duplicated in Kotlin and Swift) into the Rust core; add Kotlin and
      Swift linters.
- [ ] Accessibility (TalkBack/VoiceOver, font scaling, contrast) and the rest of M6 polish
      (CSV/PDF export).
