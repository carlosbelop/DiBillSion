import Foundation
import Observation

/// Everything one group's screen shows.
struct GroupDetail: Sendable {
    var group: GroupDto
    var members: [MemberDto]
    var transactions: [TransactionDto]
    var balances: BalancesDto
    var exponent: Int
    /// Synced through the server (ADR 0007).
    var shared: Bool
    /// What I spent in the group ("My summary"); nil until I pick who I am.
    var summary: MySummaryDto?

    func name(_ memberId: String) -> String {
        members.first { $0.id == memberId }?.displayName ?? "?"
    }

    /// Who uses this device in the group, if chosen.
    var meId: String? { group.meId }

    func format(_ minor: Int64) -> String {
        Money.format(minor, exponent: exponent, code: group.baseCurrency)
    }
}

/// A receipt being read or reviewed in the open group.
enum ScanState: Equatable {
    /// The photo is on its way to the server's model.
    case reading
    case review(ReceiptDraft)
}

struct PendingInvite: Identifiable {
    let groupName: String
    let code: String
    /// The server's `https://…/join/<code>`: clickable in chats, opens the app.
    var webLink: String?
    var id: String { code }
    var link: String { webLink ?? "dibillsion://join/\(code)" }
}

/// Talks to the Rust core. Every core call is short and blocking, so it runs off the
/// main actor; views only read the published state.
@MainActor
@Observable
final class AppModel {
    private(set) var groups: [GroupDto] = []
    /// People per group, for the group cards.
    private(set) var memberCounts: [String: Int] = [:]
    /// Groups synced through the server, for the cards.
    private(set) var sharedIds: Set<String> = []
    /// The open group, if any.
    private(set) var detail: GroupDetail?
    /// Navigation path of the groups list (group ids).
    var path: [String] = []
    /// A message for the user; cleared when dismissed.
    var message: String?
    /// The server turned this version away (ADR 0012): nothing syncs until the app is updated.
    private(set) var updateRequired = false
    /// An invite ready for the share sheet; cleared once shown.
    var invite: PendingInvite?
    /// A receipt being read or reviewed.
    private(set) var scan: ScanState?
    private var scanTask: Task<Void, Never>?
    /// The JPEG sent for the scan in progress, attached to the expense when saved (ADR 0010).
    private var scannedPhoto: Data?

    private let core: Core
    /// Nil when this build has no server.
    private let transport: SyncTransport?

    init(core: Core, transport: SyncTransport?) {
        self.core = core
        self.transport = transport
    }

    /// The app's model: the database lives in Application Support.
    static func live() -> AppModel {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let path = dir.appendingPathComponent("dibill.db").path
        do {
            return AppModel(core: try Core.open(path: path), transport: SyncTransport.fromBundle())
        } catch {
            // Without its database the app can't work at all; crash with the reason.
            fatalError("could not open \(path): \(error)")
        }
    }

    var canSync: Bool { transport != nil }

    func exponent(of code: String) -> Int? {
        (try? currencyExponent(code: code.uppercased())).map(Int.init)
    }

    // MARK: - Loading

    func refreshGroups() async {
        await run { core in try Self.loadGroups(core) } apply: { self.apply($0) }
    }

    /// Pull-to-refresh: syncs with the server, then reloads.
    func refresh() async {
        let started = Date()
        if let transport {
            let summary = await run { core in try core.sync(transport: transport) }
            noteSynced(summary)
        }
        await refreshGroups()
        if let id = detail?.group.id { await reload(id) }
        // Keep the indicator visible long enough to read as feedback.
        let left = 0.45 - Date().timeIntervalSince(started)
        if left > 0 { try? await Task.sleep(nanoseconds: UInt64(left * 1_000_000_000)) }
    }

    func open(_ groupId: String) async {
        await reload(groupId)
        syncQuietly()
    }

    func close() {
        closeScan()
        detail = nil
        Task { await refreshGroups() }
    }

    // MARK: - Groups

    /// Creates a group; `me` (if given) becomes "who I am" on this device.
    func createGroup(name: String, emoji: String?, kind: GroupKindDto, currency: String,
                     me: String, others: [String]) async {
        let name = name.trimmingCharacters(in: .whitespaces)
        let currency = currency.trimmingCharacters(in: .whitespaces).uppercased()
        let me = me.trimmingCharacters(in: .whitespaces)
        let others = others.map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
        let id = await run { core -> String in
            let id = try core.createGroup(name: name, emoji: emoji, kind: kind, baseCurrency: currency)
            if !me.isEmpty {
                try core.setMe(groupId: id, memberId: try core.addMember(groupId: id, displayName: me))
            }
            for other in others { _ = try core.addMember(groupId: id, displayName: other) }
            return id
        }
        guard let id else { return }
        await refreshGroups()
        path = [id]
    }

    func setMe(_ memberId: String?) async {
        await inGroup { core, d in try core.setMe(groupId: d.group.id, memberId: memberId) }
    }

    func setArchived(_ archived: Bool) async {
        await inGroup { core, d in try core.setGroupArchived(groupId: d.group.id, archived: archived) }
    }

    func deleteGroup() async {
        guard let id = detail?.group.id else { return }
        await run { core in try core.deleteGroup(groupId: id) }
        detail = nil
        path = []
        await refreshGroups()
    }

    // MARK: - People

    func addMember(_ name: String) async {
        let name = name.trimmingCharacters(in: .whitespaces)
        guard !name.isEmpty else { return }
        await inGroup { core, d in _ = try core.addMember(groupId: d.group.id, displayName: name) }
    }

    func setMemberActive(_ id: String, _ active: Bool) async {
        await inGroup { core, _ in try core.setMemberActive(memberId: id, active: active) }
    }

    func deleteMember(_ id: String) async {
        await inGroup { core, _ in try core.deleteMember(memberId: id) }
    }

    // MARK: - Transactions

    /// What each of `shares` comes to out of `totalMinor`, exactly as the core splits it;
    /// empty when it can't.
    func previewShares(_ totalMinor: Int64, shares: [ShareDto]) -> [Int64] {
        (try? previewSplit(totalMinor: totalMinor, shares: shares)) ?? []
    }

    /// `amountMinor` paid by `payerId`, split as `shares` (equal, parts, percentage or amounts).
    /// True when saved.
    func addExpense(title: String, amountMinor: Int64, currency: String, fxRate: String?,
                    payerId: String, shares: [ShareDto], dateDays: Int32) async -> Bool {
        let title = title.trimmingCharacters(in: .whitespaces)
        var saved = false
        await inGroup { core, d in
            _ = try core.saveTransaction(t: TransactionDto(
                id: nil, groupId: d.group.id, kind: .expense, title: title, payerId: payerId,
                currency: currency, fxRate: fxRate, dateDays: dateDays,
                items: [ItemDto(label: nil, totalMinor: amountMinor, shares: shares)],
                baseTotalMinor: nil))
        } onSuccess: { saved = true }
        return saved
    }

    /// Records a suggested reimbursement as paid (a transfer in the base currency).
    func markPaid(_ s: SuggestionDto) async {
        await inGroup { core, d in
            _ = try core.saveTransaction(t: TransactionDto(
                id: nil, groupId: d.group.id, kind: .transfer, title: "", payerId: s.fromId,
                currency: d.group.baseCurrency, fxRate: nil, dateDays: DateDays.today,
                items: [ItemDto(label: nil, totalMinor: s.amountMinor,
                                shares: [ShareDto(memberId: s.toId, parts: nil, amountMinor: s.amountMinor)])],
                baseTotalMinor: nil))
        }
    }

    func deleteTransaction(_ id: String) async {
        await inGroup { core, _ in try core.deleteTransaction(transactionId: id) }
    }

    /// Adds `memberId` to, or removes them from, one item of a saved expense (ADR 0009).
    func setItemMember(transactionId: String, itemIndex: Int, memberId: String, included: Bool) async {
        await inGroup { core, _ in
            try core.setItemMember(transactionId: transactionId, itemIndex: UInt32(itemIndex),
                                   memberId: memberId, included: included)
        }
    }

    /// Sets everyone's parts of some items of one expense (0 = not sharing), e.g. one item or
    /// the whole receipt at once. Per item, increases go first, so it never has nobody halfway.
    func setItemsParts(transactionId: String, items: [(index: Int, item: ItemDto)], parts: [String: UInt32]) async {
        await inGroup { core, _ in
            for (index, item) in items {
                var current: [String: UInt32] = [:]
                for s in item.shares { current[s.memberId] = s.parts ?? 0 }
                let ids = Set(current.keys).union(parts.keys).sorted()
                let changes = ids.compactMap { id -> (String, UInt32)? in
                    let p = parts[id] ?? 0
                    return p != (current[id] ?? 0) ? (id, p) : nil
                }
                let ordered = changes.filter { $0.1 > (current[$0.0] ?? 0) } + changes.filter { $0.1 < (current[$0.0] ?? 0) }
                for (id, p) in ordered {
                    try core.setItemParts(transactionId: transactionId, itemIndex: UInt32(index), memberId: id, parts: p)
                }
            }
        }
    }

    /// Each share of `item` in its currency, as the core splits it; empty when it can't.
    func itemShares(_ item: ItemDto) -> [Int64] {
        (try? previewSplit(totalMinor: item.totalMinor, shares: item.shares)) ?? []
    }

    // MARK: - Receipts (ADR 0008)

    /// Reads a receipt photo (already downscaled JPEG) through the server, then opens the
    /// review with everyone on every item.
    func scanReceipt(jpeg: Data) {
        guard let transport = transportOrExplain(), let d = detail else { return }
        scan = .reading
        scanTask?.cancel()
        scannedPhoto = jpeg
        let groupId = d.group.id
        scanTask = Task {
            let scanned = await run { core in
                try core.scanReceipt(transport: transport, groupId: groupId, image: jpeg, mime: "image/jpeg")
            }
            guard !Task.isCancelled, scan == .reading else { return }
            guard let scanned else {
                scan = nil
                return
            }
            let active = d.members.filter(\.active)
            let payer = d.meId.flatMap { me in active.contains { $0.id == me } ? me : nil } ?? active.first?.id ?? ""
            scan = .review(ReceiptDraft.from(
                scanned, exponent: exponent(of: scanned.currency) ?? d.exponent,
                everyone: Set(active.map(\.id)), payerId: payer, today: DateDays.today,
                untitled: String(localized: "Receipt")))
        }
    }

    /// Couldn't turn the picked image into a JPEG.
    func receiptImageFailed() {
        message = String(localized: "Couldn’t open that image. Try another one.")
    }

    func editReceipt(_ change: (inout ReceiptDraft) -> Void) {
        guard case .review(var draft) = scan else { return }
        change(&draft)
        scan = .review(draft)
    }

    /// Leaves the scan: a reading in flight is dropped when it comes back.
    func closeScan() {
        scanTask?.cancel()
        scanTask = nil
        scannedPhoto = nil
        scan = nil
    }

    /// Saves the reviewed receipt as one expense with an item per line. The draft stays
    /// open if saving fails, so nothing typed is lost.
    func saveReceipt() async {
        guard case .review(let draft) = scan, let d = detail,
              let exp = exponent(of: draft.currency) else { return }
        let foreign = draft.currency != d.group.baseCurrency
        let items = draft.items(exponent: exp, memberOrder: d.members.map(\.id))
        let title = draft.title.trimmingCharacters(in: .whitespaces)
        let rate = foreign ? Money.parseRate(draft.rate) : nil
        let photo = scannedPhoto
        await inGroup { core, d in
            let id = try core.saveTransaction(t: TransactionDto(
                id: nil, groupId: d.group.id, kind: .expense, title: title, payerId: draft.payerId,
                currency: draft.currency, fxRate: rate, dateDays: draft.dateDays, items: items,
                baseTotalMinor: nil))
            if let photo { _ = try core.setReceiptImage(transactionId: id, image: photo, mime: "image/jpeg") }
        } onSuccess: {
            scannedPhoto = nil
            scan = nil
        }
    }

    /// A receipt photo: from this phone, else downloaded once from the server; nil if unavailable.
    func receiptImage(_ id: String) async -> Data? {
        let transport = self.transport
        return await run(quiet: true) { core -> Data? in
            if let local = try core.receiptImageLocal(imageId: id) { return local.bytes }
            guard let transport else { return nil }
            return try core.receiptImage(transport: transport, imageId: id).bytes
        } ?? nil
    }

    /// What each member owes for the draft, summed over its items exactly as the core splits them.
    func receiptShares(_ draft: ReceiptDraft, memberOrder: [String]) -> [String: Int64] {
        guard let exp = exponent(of: draft.currency) else { return [:] }
        var totals: [String: Int64] = [:]
        for item in draft.items(exponent: exp, memberOrder: memberOrder) {
            guard let parts = try? previewSplit(totalMinor: item.totalMinor, shares: item.shares) else { return [:] }
            for (share, part) in zip(item.shares, parts) { totals[share.memberId, default: 0] += part }
        }
        return totals
    }

    // MARK: - Sharing (ADR 0006/0007)

    /// Shares the open group (first time) and prepares its invite for the share sheet.
    /// Only the person who shared it can invite.
    func shareGroup() async {
        guard let transport = transportOrExplain(), let d = detail else { return }
        let id = d.group.id
        let dto = await run { core -> InviteDto in
            if try !core.isShared(groupId: id) { _ = try core.shareGroup(transport: transport, groupId: id) }
            return try core.invite(transport: transport, groupId: id)
        }
        guard let dto else { return }
        await reload(id)
        await refreshGroups()
        invite = PendingInvite(groupName: d.group.name, code: dto.code, webLink: dto.link)
    }

    /// Turns the invite link off; inviting again makes a new one.
    func turnOffInvite() async {
        guard let transport = transportOrExplain(), let id = detail?.group.id else { return }
        let done: Void? = await run { core in try core.turnOffInvite(transport: transport, groupId: id) }
        if done != nil {
            message = String(localized: "The invite link is off. Inviting again creates a new link.")
        }
    }

    /// Joins from an invite link or a bare code, then opens the group.
    func join(_ linkOrCode: String) async {
        guard let transport = transportOrExplain() else { return }
        let code = Self.inviteCode(from: linkOrCode)
        let id = await run(joining: true) { core in try core.joinGroup(transport: transport, code: code) }
        guard let id else { return }
        await refreshGroups()
        path = [id]
    }

    /// "dibillsion://join/abc?x" or "https://…/join/abc" or " abc " -> "abc".
    nonisolated static func inviteCode(from linkOrCode: String) -> String {
        let trimmed = linkOrCode.trimmingCharacters(in: .whitespacesAndNewlines)
        let last = trimmed.split(separator: "/").last.map(String.init) ?? trimmed
        return String(last.split(separator: "?", omittingEmptySubsequences: false).first ?? "")
    }

    private func transportOrExplain() -> SyncTransport? {
        if transport == nil {
            message = String(localized: "This version of the app isn’t connected to a sync server yet.")
        }
        return transport
    }

    /// Background sync: offline or server trouble stays quiet until the next try.
    private func noteSynced(_ summary: SyncSummary?) {
        if summary != nil { updateRequired = false }
        noteUnshared(summary)
    }

    /// Says once that groups stopped syncing because the server no longer has them.
    private func noteUnshared(_ summary: SyncSummary?) {
        guard let n = summary?.unshared, n > 0 else { return }
        message = String(localized: "\(Int(n)) shared groups are no longer on the server, so they stopped syncing. They stay on this phone; invite people again to share them.")
    }

    private func syncQuietly() {
        guard let transport else { return }
        Task {
            let summary = await run(quiet: true) { core in try core.sync(transport: transport) }
            noteSynced(summary)
            if let summary, summary.pulled > 0 || summary.unshared > 0 {
                await refreshGroups()
                if let id = detail?.group.id { await reload(id) }
            }
        }
    }

    // MARK: - Plumbing

    private struct Loaded: Sendable {
        var groups: [GroupDto]
        var counts: [String: Int]
        var shared: Set<String>
    }

    nonisolated private static func loadGroups(_ core: Core) throws -> Loaded {
        let groups = try core.groups()
        var counts: [String: Int] = [:]
        var shared: Set<String> = []
        for g in groups {
            counts[g.id] = try core.members(groupId: g.id).count
            if try core.isShared(groupId: g.id) { shared.insert(g.id) }
        }
        return Loaded(groups: groups, counts: counts, shared: shared)
    }

    private func apply(_ loaded: Loaded) {
        groups = loaded.groups
        memberCounts = loaded.counts
        sharedIds = loaded.shared
    }

    private func reload(_ groupId: String) async {
        let loaded = await run { core -> GroupDetail? in
            guard let group = try core.groups().first(where: { $0.id == groupId }) else { return nil }
            return GroupDetail(
                group: group,
                members: try core.members(groupId: groupId),
                transactions: try core.transactions(groupId: groupId),
                balances: try core.balances(groupId: groupId),
                exponent: Int(try currencyExponent(code: group.baseCurrency)),
                shared: try core.isShared(groupId: groupId),
                summary: try group.meId.map { try core.mySummary(groupId: groupId, memberId: $0) })
        }
        if let loaded { detail = loaded }
    }

    /// Runs `work` against the open group, then reloads it and the cards, and syncs.
    private func inGroup(_ work: @escaping @Sendable (Core, GroupDetail) throws -> Void,
                         onSuccess: () -> Void = {}) async {
        guard let d = detail else { return }
        let ok: Void? = await run { core in try work(core, d) }
        guard ok != nil else { return }
        onSuccess()
        await reload(d.group.id)
        await refreshGroups() // the cards show my balance
        syncQuietly()
    }

    /// Runs blocking core work off the main actor. Errors become `message` (unless
    /// `quiet`) and a nil result. `joining`: a "not found" means the invite, not a group.
    @discardableResult
    private func run<T>(quiet: Bool = false, joining: Bool = false, _ work: @escaping @Sendable (Core) throws -> T,
                        apply: (T) -> Void = { _ in }) async -> T? {
        let core = self.core
        let result = await Task.detached(priority: .userInitiated) { () -> Result<T, Error> in
            Result { try work(core) }
        }.value
        switch result {
        case .success(let value):
            apply(value)
            return value
        case .failure(let error):
            let outdated = Self.isUpdateRequired(error)
            // Even a quiet sync says this once: it won't fix itself. The notice stays.
            if !quiet || (outdated && !updateRequired) {
                message = Self.describe(error, joining: joining)
            }
            if outdated { updateRequired = true }
            return nil
        }
    }

    nonisolated static func isUpdateRequired(_ error: Error) -> Bool {
        if case .Server(let code, _)? = error as? CoreError { return code == "update_required" }
        return false
    }

    /// A message for the user in their language.
    nonisolated static func describe(_ error: Error, joining: Bool = false) -> String {
        guard let e = error as? CoreError else {
            return String(localized: "Something in the form isn’t valid.")
        }
        switch e {
        case .NotFound: return String(localized: "That item no longer exists.")
        case .UnknownCurrency(let code):
            return String(localized: "“\(code)” isn’t a currency we know. Use a three-letter code such as EUR.")
        case .MissingRate: return String(localized: "Enter the exchange rate.")
        case .InvalidRate: return String(localized: "The exchange rate must be a number greater than zero.")
        case .UnknownMember: return String(localized: "That person isn’t in this group.")
        case .MemberInactive:
            return String(localized: "Someone in this expense no longer takes part in new expenses.")
        case .MemberHasHistory:
            return String(localized: "This person already appears in expenses, so they can’t be removed. Deactivate them instead.")
        case .InvalidSplit: return String(localized: "The split doesn’t add up. Check the amounts and who is included.")
        case .InvalidInput: return String(localized: "Something in the form isn’t valid.")
        case .Storage: return String(localized: "Couldn’t save to this device. Try again.")
        case .Offline:
            return String(localized: "No connection. Your changes are saved on this phone and will sync later.")
        case .Server(let code, _):
            switch code {
            // Outside joining, a shared group the server doesn't have (e.g. after a move).
            case "not_found" where joining:
                return String(localized: "That invite link isn’t valid any more. Ask for a new one.")
            case "not_found":
                return String(localized: "A shared group isn’t on the server any more, so it can’t sync. Its data is still on this phone; delete the group if you don’t need it.")
            case "forbidden": return String(localized: "Only the person who shared this group can do that.")
            case "receipts_disabled":
                return String(localized: "Receipt scanning isn’t available on this server yet.")
            case "limit_reached": return String(localized: "No receipt scans left for now. Try again tomorrow.")
            case "unreadable":
                return String(localized: "Couldn’t read a receipt in that photo. Try again with the whole receipt flat, in focus and well lit.")
            case "provider_failed": return String(localized: "The receipt reader isn’t responding. Try again in a moment.")
            case "too_large": return String(localized: "Couldn’t open that image. Try another one.")
            case "update_required":
                return String(localized: "This version is too old to sync. Update the app; your changes are saved on this phone and will sync afterwards.")
            default: return String(localized: "The server couldn’t handle that right now. Try again in a moment.")
            }
        }
    }
}
