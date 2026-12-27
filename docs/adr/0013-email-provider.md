# ADR 0013: Email through Scaleway Transactional Email

- Status: accepted
- Date: 2026-12-27

## Context

Signing in needs an emailed code (ADR 0011). Sending from our own server would mostly land in spam.
We expect tens to a few hundred emails a month at first, and every address is personal data, so a
provider in the EU makes the privacy work simpler.

Compared in December 2026 (prices from public pages; check before relying on them):

| | Based / data | Small volume | Notes |
|---|---|---|---|
| **Scaleway** | France / France | 300 a month free, then €0.25 per 1000, no monthly fee | No tracking or branding |
| Lettermint | Netherlands / EU | 300 a month free, then from €10 a month | Small, young company |
| Brevo | France | 300 a day free | Free plan adds "Sent with Brevo"; a marketing suite |
| Resend | US | 3000 a month, 100 a day free | Data transfer outside the EU to justify |

## Decision

- Scaleway Transactional Email, over its HTTPS API (`AUTH_MAIL=scaleway`). The API key can do nothing
  but create emails.
- Emails come from a subdomain, `mail.dibillsion.com`. Its reputation and records stay apart from the
  main domain, which stays free for a real mailbox later (contact, privacy requests).
- Emails are plain text, with the code in the body and not in the subject. Scaleway deletes the body
  once it's delivered but keeps the subject, addresses and delivery log while the domain is active.
- A failed send isn't retried. The person asks for another code.

## Consequences

- Recipients' addresses stay in Scaleway's delivery log. The privacy policy has to say so, and
  deleting an account (A8) doesn't clear it: Scaleway does that on request, and plans shorter
  retention in 2027.
- Scaleway stops sending to addresses that bounced, for a while. Someone who mistyped their address
  isn't affected; someone whose mailbox was full may need unblocking in the console.
- Changing provider means another variant of `Mailer` and new DNS records, nothing in the apps.
