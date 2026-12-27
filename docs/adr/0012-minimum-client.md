# ADR 0012: Minimum client version

- Status: accepted
- Date: 2026-12-27

## Context

An app skips sync ops it doesn't know (ADR 0005) and moves its cursor past them, so after updating
it never reads them. Testers update by hand, so old and new versions live together for weeks.
Accounts (ADR 0011) and the coming change history would hit this. The server needs a way to turn
away apps that are too old before newer ones start sending things they'd lose.

## Decision

- `dibill-proto` has `CLIENT_VERSION`, one integer for both apps. It goes up by one whenever a new
  app writes something older apps would drop or misread, or relies on a new server contract. It
  isn't the app's version: Android and iOS number their builds differently, and most
  releases don't change it.
- Every request carries it in the `X-DiBill-Client` header. The core supplies the number in
  `HttpRequest`; the platform transport only copies it. No header, or one that isn't a number,
  means version 0: every app from before this ADR.
- The server's `DIBILL_MIN_CLIENT` (default 0, everyone) is the lowest version it serves. Below it,
  every `/v1` call answers 426 with the code `update_required`, before looking at the token.
  `/health` and the join page are never blocked.
- The app shows a notice while it is turned away. Everything stays usable on the phone, and changes
  stay queued and go out after updating: a rejected call never touches the cursor or the queue.

## Consequences

- Order for a change that needs it: release the apps with the new `CLIENT_VERSION`, let people
  update, raise `DIBILL_MIN_CLIENT`, and only then turn on whatever writes the new data.
- Apps from before this ADR don't know `update_required` and show their generic "the server couldn't
  handle that" message. Tell testers directly the first time the minimum goes up.
