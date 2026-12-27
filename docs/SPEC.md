# Functional specification

> What **DiBillSion** does: features, flows, data model and calculation rules (milestone M1).
>
> Status: **v3.0** (v2 approved by the owner on 2026-10-25, closes M1; v2.1 adds the percentage
> split from the owner's tester feedback of 2026-11-10; v2.2 adds "My summary" and moves the
> group's people into its menu, owner request of 2026-11-23; v3.0 makes an account required, owner
> decision of 2026-12-27, not built yet: see TODO, A). Items marked **(open)** are product
> decisions still to make. Changes from now on go through a PR that bumps the version.

## 1. Features

### 1.1 v1 (MVP, milestones M3–M6)
- **Groups.** Create, rename, archive, restore and delete a group. A group has a name, an
  optional emoji, a kind (trip, home, couple, event, project, other) and one base currency.
- **Members.** Named participants inside a group; anyone in the group can act for any of them.
  Each user picks "who I am" in the group and can change it. Several users may pick the same
  person; the picker shows which names somebody has already chosen.
- **Transactions**, three kinds:
  - *Expense*: one member paid for something shared by some members.
  - *Income*: one member received money that belongs to some members (a refund, a deposit
    returned, selling shared stuff).
  - *Transfer*: one member paid another back (a reimbursement).
- **Split modes** for expenses and incomes: equally, by parts (integer weights), by percentage
  and by exact amounts. The same modes apply to each receipt item and to the whole receipt at
  once. Each member can be included or excluded per transaction. A mixed mode (some exact
  amounts, the rest by parts) is supported by the data model; the UI may come later.
- **Line items.** Every expense is a list of items, each split on its own. A manual expense
  is a single item. Receipt scanning (M7) only has to fill the items.
- **Multiple currencies.** Each transaction has its own currency and a stored exchange rate
  to the group's base currency, pre-filled and editable. The editor remembers the last
  currency used in the group.
- **Balances** per member, and **suggested reimbursements** that settle the group. Marking a
  suggestion as paid records a transfer.
- **My summary.** For "who I am" in the group: what I've spent (my share of every expense)
  and that as a percentage of the group's spending, then *Expenses I paid* and *Expenses I'm
  in* (the two lists can overlap). A receipt shows as one row saying whether I'm in some or
  every item; any row opens the expense like the expenses tab does.
- **Categories.** A small built-in set (accommodation, groceries, restaurants, transport,
  entertainment, shopping, health, rent and bills, other) plus custom categories (name + emoji).
- **Statistics.** Spending by category, for "me" or for the whole group, by month, year or all
  time.
- **Search** within a group's transactions; **duplicate** a transaction.
- **Offline first.** Everything except sharing, joining and uploading attachments works with
  no connection; changes sync when the device is online (M5).
- **Invites (M5).** A share link and its QR code. Opening the link installs or opens the app,
  then the user claims an existing placeholder member or joins as a new one. The group owner
  can turn the link off or regenerate it.
- **Attachments (M6).** Photos or PDFs on a transaction (camera or gallery).
- **Export (M6).** CSV of all transactions, and a PDF summary with balances.
- **Accounts.** Required. Signing in takes an email address and the one-time code sent to it;
  there are no passwords. All the user's groups sync to their account and appear on every device
  they sign in on. Once signed in, everything already on the device stays usable offline, with a
  warning that it may not be up to date. Sign out on this device or everywhere. Account deletion
  and data export inside the app (ADR 0011).
- **Languages:** English and Spanish at launch.

### 1.2 Exact to the cent (all milestones)
Every amount, share and balance is a whole number of the currency's smallest unit. Shares of an item
always add up to the item, balances always add up to exactly zero, and once everyone pays the
suggested reimbursements every balance is exactly zero. A split never leaves a stray cent that nobody
owes, and a list never shows shares that add up to more or less than the total. (Keeping fractional
shares and rounding each balance on its own would leave such cents behind.)

### 1.3 Differentiator (M7)
- **Receipt scanning.** Take a photo of a receipt → the server's VLM returns line items
  (label, quantity, unit price, line total, discounts, tax, tip) → the user edits them and
  assigns each item to members ("everyone" by default) → one expense with many items.

## 2. User flows

1. **First run.** Sign in: email → code from the email. Then create a group: name, base currency (defaults to the device locale's
   currency), member names including "me". Optionally invite now (link, QR) or later.
2. **Add an expense.** Amount → title → paid by (defaults to "me") → date (today) → split
   (equally among everyone by default) → optional category, currency, attachment. Save works
   offline. Leaving with unsaved changes asks for confirmation.
3. **Foreign currency.** Picking a currency other than the base one shows the rate
   (pre-filled, editable) and the converted amount live.
4. **Check balances.** The balances tab lists each member's net amount and a status card
   ("you owe", "you are owed", "settled"). Suggested reimbursements are listed below.
5. **Settle.** Tapping a suggestion offers "mark as paid", which records a transfer for that
   amount. The amount can be edited (partial payment).
6. **Join a group.** Open an invite link → sign in if needed → pick "who I am" among the group's
   people (names somebody already chose are marked, and can still be picked), or join as a new
   member.
7. **Remove a member.** Only possible when their balance is zero and they are not in any
   transaction; otherwise the member can be *deactivated*: hidden from new splits, kept in
   history and balances. (Deliberately different from silently redistributing their share.)
8. **Scan a receipt (M7).** Camera → progress → editable item list → assign members per item
   → save as one expense.
9. **Group screen.** Three tabs: expenses, balances and my summary. The group's menu (⋯)
   holds *Participants* (add, deactivate or remove people), inviting, "who I am", archive and
   delete. Without "who I am" the summary tab asks for it.

## 3. Data model

Base: [PLAN §3.4](PLAN.md), refined:

```
Group(id, name, emoji?, kind, base_currency, created_at, archived_at?, invite_token?, invite_enabled)
Member(id, group_id, display_name, status: active|inactive, created_at)
User(id, email, created_at)                              -- server only
Claim(user_id, group_id, member_id)                      -- "who I am"; not unique per member
Transaction(id, group_id, kind: expense|income|transfer, title, payer_id, currency,
            fx_rate_to_base?, date, category_id?, created_by?, receipt_id?, created_at, updated_at)
  -- fx_rate_to_base is null when currency == base currency
  -- transfer: payer_id = sender, exactly one share with the receiver
ExpenseItem(id, transaction_id, position, label?, qty?, unit_minor?, total_minor)
ItemShare(item_id, member_id, mode: parts|amount, weight?, amount_minor?)
Category(id, group_id?, name, emoji, builtin)
Attachment(id, transaction_id, mime, uri, uploaded_at?)
Receipt(id, image_ref, status, vlm_raw_json, parsed_at)
Op(id, group_id, device_id, lamport, kind, payload)      -- sync op-log (M5)
```
- IDs are UUID v7, created offline.
- Money is `i64` minor units of the stated currency; rates are decimals (never floats).
- One payer per transaction. Multiple payers are modelled as several transactions.

## 4. Calculation rules (with worked examples)

All rules are deterministic: same inputs give the same output on every device, regardless of
language, locale or member names. Ties are broken by member id.

- **Split.** Integer cents, largest-remainder method. Leftover cents go to the members with the
  largest fractional parts, ties to the lowest member id.
  10.00 € split equally among A, B, C → A 3.34, B 3.33, C 3.33.
  10.00 € split 2:1:1 → 5.00, 2.50, 2.50.
- **Items.** Each item is split independently among its own members.
  A pays a 31.50 € receipt: pizza 12.00 (A, B), salad 8.50 (C), drinks 11.00 (A, B, C) →
  A owes 6.00 + 3.67, B owes 6.00 + 3.67, C owes 8.50 + 3.66; A's balance is +21.83.
- **Currency conversion:** each foreign amount is converted once into the group's base currency with the
  rate stored on the expense, then rounded to the nearest minor unit, halves away from zero (ADR 0002).
  10.00 USD at 0.9215 → 9.215 € → 9.22 €. A refund of −10.00 USD converts to exactly −9.22 €.
  1,234 JPY at 0.0061 → 7.5274 € → 7.53 €. Every currency uses its own ISO 4217 minor unit
  (JPY 0 decimals, KWD 3), never a fixed 2.
- **Multi-item expenses in a foreign currency:** the receipt total is converted once, then spread over the
  items in proportion to their original amounts (largest remainder, ties to the earlier item), so the
  converted items always add up to the converted total.
  Receipt 12.00 + 8.50 + 11.00 = 31.50 USD at 0.9215 → 29.03 € → items 11.06 + 7.83 + 10.14 €.
- **Balances.** `paid − owed` per member in base currency. For an income the signs flip: the
  receiver's balance goes down by the total and each share's balance goes up. A transfer
  raises the sender and lowers the receiver. Balances always sum to exactly zero.
- **Settle-up.** Greedy: repeatedly match the largest debtor with the largest creditor (ties
  by member id). At most `n − 1` transfers. Applying all suggestions zeroes every balance.
  Balances A +18.00, B −6.00, C −12.00 → C pays A 12.00, B pays A 6.00.
  Balances A +6.00, B +4.00, C −4.00, D −6.00 → D pays A 6.00, C pays B 4.00 (2 transfers; paying
  creditors one after another in list order would need 3).
  The result never depends on names, language or the order members were listed in.
- **Exact-amount splits** must add up to the item total; the editor shows the difference and
  blocks saving until it is zero.
- **Percentage splits** are parts in hundredths of a percent (12.5 % → 1250), reduced to their
  smallest form (50/30/20 % → 5/3/2), so they go through the same largest-remainder split and
  nothing new is stored or synced. Percentages take at most two decimals and must add up to
  exactly 100 %; the editor shows what's left and blocks saving until then.
  10.00 € split 33.33/33.33/33.34 % → parts 3333:3333:3334 → 3.33, 3.33, 3.34.
- **Mixed splits:** fixed amounts first; the remainder (never negative) is split by parts.
- **My summary.** In base currency. *Spent* = the sum of my exact shares (the same split the
  balances use) over every expense; incomes and transfers are not spending. *Group spending* =
  the sum of every expense's total. The percentage is spent / group spending in hundredths of a
  percent, rounded half up, shown with one decimal. I'm *in* an item when my share of it is
  non-zero (parts or amount); a receipt says "some items" or "every item".
  Flat of A, B, C: B pays a 14.00 € receipt (9.00 for A, B, C; 5.00 for B only), A pays a
  10.00 € dinner for B and C and a 6.00 € bill for everyone → A spent 3.00 + 2.00 = 5.00 €
  of 30.00 € = 16.7 %; *paid* lists the dinner and the bill; *in* lists the receipt ("1 of 2
  items") and the bill. Everyone's *spent* adds up to the group's spending.
- **Display.** A transaction in a foreign currency shows both the original amount and the converted
  amount, in lists and in details. Amount fields accept only as many decimals as the currency has.

## 5. Edge cases

- **Zero-amount expense:** allowed (placeholder), affects nothing.
- **Nobody included:** cannot save. Every item needs at least one member with a non-zero weight.
- **Payer not included:** allowed (paid for others only).
- **Rate:** must be positive. Changing the group's base currency does **not** rewrite old
  rates silently; the user is asked to confirm a re-conversion.
- **Rate entry:** the rate field shows a suggested market rate (needs the backend, M5) that the user
  can accept or overwrite; offline, the last rate used for that currency pair is suggested.
- **Overflow:** amounts beyond `i64` minor units are rejected, never wrapped.
- **Deactivated member:** keeps their balance; can still settle; cannot be picked for new
  splits.
- **Concurrent offline edits (M5):** last writer wins per field (Lamport clock), deletes are
  tombstones. (Covered by the sync design in M5.)
- **Destructive or money-moving actions** (delete a transaction or person, mark a reimbursement as
  paid) ask for confirmation first.
- **Removing a member** keeps their past shares and their balance as they are; nothing is spread over
  the others (see flow 7).
- **Offline:** a banner says so and when the group last synced. Signing in for the first time
  needs a connection.
- **Signing out with changes not uploaded yet:** the user is warned that they would be lost.
- **Deleted account:** it is only separated from the person's name in each group. The person, their
  expenses and everyone's balances stay as they are.
- **Invite link turned off:** opening it shows "link no longer valid".
- **Receipt items with discounts (M7):** negative lines are folded into the item they apply to
  before splitting; a receipt never yields a negative item.

## 6. Out of scope (v1)

- Banking features: payment requests, payment links, card transactions, open banking, IBANs.
- Shared photo albums per group.
- Importing from other apps (may come after v1).
- Multiple payers in one transaction (use several transactions).
- Ads, in-app purchases, passwords and social logins (Apple, Google; may come after v1).
- Recurring expenses (open: check whether users expect them).
