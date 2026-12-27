# ADR 0011: Accounts with an emailed one-time code

- Status: accepted (product decisions by the owner, 2026-12-27)
- Date: 2026-12-27
- Changes ADR 0006: devices stop being anonymous; group access moves from devices to accounts.

## Context

The server knows only random device tokens. Losing a phone or reinstalling loses the shared groups,
a person's phones can't share groups without an invite, and nothing can say *who* changed an
expense. SPEC v2 made accounts optional; the owner decided they are required.

Owner's decisions:
1. Sign-in is by email, with a one-time code. No passwords.
2. An account is required. Someone who has already signed in keeps using their groups offline,
   with a warning that they are offline and may not be seeing the latest changes.
3. "Who am I" stays: joining a group still asks which person you are. Several accounts may pick
   the same person. The picker shows which names somebody already uses.
4. Deleting an account only separates it from the person's name in each group. The person and
   their expenses stay.

The rest of this ADR is the technical design that follows from them.

## Decision

### Signing in
- `POST /v1/auth/code {email}` emails a 6-digit code and always gives the same answer, so nobody
  can find out which emails have an account. `POST /v1/auth/verify {email, code}` signs the
  calling device in, and creates the account the first time.
- A code lasts 10 minutes, works once and dies after 5 wrong attempts. Asking for a new one
  replaces it. Only a keyed hash (HMAC with a server secret) is stored: a plain hash of 6 digits
  is trivially reversed. Sending is limited per email and per IP address.
- Emails are trimmed and lowercased, and otherwise compared as typed. Email addresses never go
  into ops, logs or answers to other people.
- The session is the device token we already have (256 random bits, stored as SHA-256). Signing in
  links the device to the account; ops keep naming the device, so the op format doesn't change.
  Signing out revokes that token; "sign out everywhere" revokes all of the account's tokens.
- Mail goes through one small interface: a provider's HTTPS API in production (provider and key
  from the server's environment, choice pending) and a sender that writes to the log for
  development, which must be turned on explicitly.
- App stores must be able to sign in to review the app. A single review address with a fixed code
  can be set in the server's environment; it is off by default.

### Groups belong to accounts
- Membership and ownership move from devices to accounts. When a device signs in, its
  memberships and the groups it owns become the account's.
- `GET /v1/groups` lists the account's groups, so a new phone downloads them all.
- Every group is uploaded once its owner is signed in, not only the ones they invited people to.
  Otherwise "signed in" would wrongly suggest that a group is safe if the phone is lost. The
  sign-in screen says so before it happens.

### Who am I
- The choice stays on the device (`group_prefs`) so it works offline, and is also sent to the
  server as a *claim*: at most one person per account and group, any number of accounts per
  person. The account's other phones pick it up.
- `GET /v1/groups/{id}/claims` returns, per claimed person, how many accounts chose them and
  whether the caller is one. Never emails. The picker marks those names as already chosen but
  still lets you pick them. Offline it shows the last known claims.
- Claims are not ops: they are about accounts, they must disappear with the account, and ops
  can't be erased.

### Offline
- A signed-in device opens and works without a connection for as long as it stays signed in; the
  token has no expiry. A banner says that you're offline, when it last synced, and that
  what you see may be out of date. Edits still queue as today (ADR 0005).
- The first sign-in needs a connection.
- Signing out removes the groups from the phone, after trying to sync and warning about
  changes that haven't been uploaded.

### Existing installs
- After updating, the app asks for the email. The phone's groups stay where they are, and shared
  ones stay shared because the device keeps its token and memberships.
- Until they sign in they can put it off, so nobody is locked out of their data by a bad
  connection or a mail outage. Once every tester has an account the server starts refusing
  devices without one, using the minimum client version (ADR 0012).

### Deleting an account
- Deletes the email, codes, sessions, memberships and claims. Ops, people and expenses stay; the
  history shows "deleted account" for its changes.
- Groups with no other account are deleted from the server. A group the account owned passes to
  the account that joined earliest.
- The name in the group is group content and stays, as the owner decided. Whether that satisfies
  a GDPR erasure request is a question for the data-protection adviser (TODO, E). Any
  member can rename a person.

## Consequences

- The server now stores personal data (emails). Backups must be encrypted before launch, and the
  privacy policy and the mail provider's data processing agreement become blocking.
- Signing in depends on email arriving: `dibillsion.com` needs SPF, DKIM and DMARC records.
- Whoever controls the mailbox controls the account. Acceptable here: the app moves no money.
- Apple's review guidelines object to requiring an account when an app's main features don't need
  one. Ours are about sharing a group, and we should say so in the review notes; it is a risk to
  watch at the first external review.
- Two accounts with the same person see the same balance as "mine". That is intended (a couple,
  or one person with two emails).
