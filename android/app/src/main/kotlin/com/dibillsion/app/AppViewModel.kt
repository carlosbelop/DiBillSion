package com.dibillsion.app

import android.app.Application
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.Log
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.dibillsion.core.BalancesDto
import com.dibillsion.core.Core
import com.dibillsion.core.CoreException
import com.dibillsion.core.GroupDto
import com.dibillsion.core.GroupKindDto
import com.dibillsion.core.ItemDto
import com.dibillsion.core.MemberDto
import com.dibillsion.core.MySummaryDto
import com.dibillsion.core.ShareDto
import com.dibillsion.core.SyncSummary
import com.dibillsion.core.TransactionDto
import com.dibillsion.core.TransactionKindDto
import com.dibillsion.core.currencyExponent
import com.dibillsion.core.previewSplit
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.io.IOException
import java.time.LocalDate

/** Everything one group's screen shows. */
data class GroupDetail(
    val group: GroupDto,
    val members: List<MemberDto>,
    val transactions: List<TransactionDto>,
    val balances: BalancesDto,
    val exponent: Int,
    /** Synced through the server (ADR 0007). */
    val shared: Boolean = false,
    /** What I spent in the group ("My summary"); null until I pick who I am. */
    val summary: MySummaryDto? = null,
) {
    fun name(memberId: String): String = members.firstOrNull { it.id == memberId }?.displayName ?: "?"

    /** Who uses this device in the group, if chosen. */
    val meId: String? get() = group.meId
}

data class UiState(
    val groups: List<GroupDto> = emptyList(),
    /** People per group, for the group cards. */
    val memberCounts: Map<String, Int> = emptyMap(),
    val detail: GroupDetail? = null,
    val error: String? = null,
    val refreshing: Boolean = false,
    /** Groups synced through the server, for the cards. */
    val sharedIds: Set<String> = emptySet(),
    /** An invite ready to hand to the share sheet; cleared once shown. */
    val invite: PendingInvite? = null,
    /** A receipt being read or reviewed in the open group. */
    val scan: ScanState? = null,
    /** The server turned this version away (ADR 0012): nothing syncs until the app is updated. */
    val updateRequired: Boolean = false,
)

sealed interface ScanState {
    /** The photo is on its way to the server's model. */
    data object Reading : ScanState

    data class Review(val draft: ReceiptDraft) : ScanState
}

/** [webLink] is the server's `https://…/join/<code>`: clickable in chats, opens the app. */
data class PendingInvite(val groupName: String, val code: String, val webLink: String? = null) {
    val link: String get() = webLink ?: "dibillsion://join/$code"
}

/**
 * Talks to the Rust core. Every core call is short and blocking, so it runs on
 * [Dispatchers.IO]; the UI only observes [state].
 */
class AppViewModel(app: Application) : AndroidViewModel(app) {
    private val coreLazy = lazy { Core.open(File(app.filesDir, "dibill.db").absolutePath) }
    private val core: Core by coreLazy

    /** Null when this build has no server (release until hosting is decided). */
    private val transport: SyncTransport? = BuildConfig.SYNC_URL.takeIf { it.isNotEmpty() }?.let(::SyncTransport)

    private val _state = MutableStateFlow(UiState())
    private var scanJob: Job? = null

    /** The JPEG sent for the scan in progress, attached to the expense when it's saved (ADR 0010). */
    @Volatile private var scannedPhoto: ByteArray? = null
    val state: StateFlow<UiState> = _state.asStateFlow()

    init {
        refreshGroups()
    }

    fun exponentOf(code: String): Int? = try {
        currencyExponent(code.uppercase()).toInt()
    } catch (_: CoreException) {
        null
    }

    fun dismissError() = _state.update { it.copy(error = null) }

    fun refreshGroups() = launchCore { loadGroups() }

    private fun loadGroups() {
        val groups = core.groups()
        val counts = groups.associate { it.id to core.members(it.id).size }
        val shared = groups.filter { core.isShared(it.id) }.map { it.id }.toSet()
        _state.update { it.copy(groups = groups, memberCounts = counts, sharedIds = shared) }
    }

    /** Creates a group; [me] (if given) becomes "who I am" on this device. */
    fun createGroup(name: String, emoji: String?, kind: GroupKindDto, currency: String, me: String, others: List<String>) =
        launchCore {
            val id = core.createGroup(name.trim(), emoji, kind, currency.trim().uppercase())
            me.trim().takeIf { it.isNotEmpty() }?.let { core.setMe(id, core.addMember(id, it)) }
            others.map { it.trim() }.filter { it.isNotEmpty() }.forEach { core.addMember(id, it) }
            loadGroups()
            loadDetail(id)
        }

    /** Pull-to-refresh: syncs shared groups with the server, then reloads. */
    fun refresh() {
        _state.update { it.copy(refreshing = true) }
        viewModelScope.launch {
            // Keep the indicator visible long enough to read as feedback.
            val minimum = launch { delay(450) }
            withContext(Dispatchers.IO) {
                try {
                    transport?.let { core.sync(it) }?.let(::noteSynced)
                } catch (e: CoreException) {
                    _state.update { it.copy(error = describe(e)) }
                }
                try {
                    loadGroups()
                    _state.value.detail?.let { loadDetail(it.group.id) }
                } catch (e: CoreException) {
                    _state.update { it.copy(error = describe(e)) }
                }
            }
            minimum.join()
            _state.update { it.copy(refreshing = false) }
        }
    }

    fun setMe(memberId: String?) = inGroup { core.setMe(it.group.id, memberId) }

    fun setArchived(archived: Boolean) = inGroup { core.setGroupArchived(it.group.id, archived) }

    fun deleteGroup() = launchCore {
        val d = _state.value.detail ?: return@launchCore
        core.deleteGroup(d.group.id)
        _state.update { it.copy(detail = null) }
        loadGroups()
    }

    /**
     * What each member's equal share of [totalMinor] comes to, computed by the core so
     * the editor shows the same cents that will be saved. Empty when it can't split.
     */
    fun previewEqualSplit(totalMinor: Long, among: List<String>): List<Long> = try {
        previewSplit(totalMinor, among.map { ShareDto(it, 1u, null) })
    } catch (_: CoreException) {
        emptyList()
    }

    fun openGroup(id: String) = launchCore {
        loadDetail(id)
        syncQuietly()
    }

    /**
     * Shares the open group (first time) and prepares its invite for the share sheet.
     * Only the person who shared it can invite (ADR 0006).
     */
    fun shareGroup() = launchCore {
        val t = transportOrExplain() ?: return@launchCore
        val d = _state.value.detail ?: return@launchCore
        if (!core.isShared(d.group.id)) core.shareGroup(t, d.group.id)
        val invite = core.invite(t, d.group.id)
        loadDetail(d.group.id)
        loadGroups()
        _state.update { it.copy(invite = PendingInvite(d.group.name, invite.code, invite.link)) }
    }

    fun inviteShown() = _state.update { it.copy(invite = null) }

    /** Turns the invite link off; inviting again makes a new one. */
    fun turnOffInvite() = launchCore {
        val t = transportOrExplain() ?: return@launchCore
        val d = _state.value.detail ?: return@launchCore
        core.turnOffInvite(t, d.group.id)
        _state.update { it.copy(error = getApplication<Application>().getString(R.string.invite_turned_off)) }
    }

    /** Joins from an invite link or a bare code, then opens the group. */
    fun join(linkOrCode: String) = launchCore(joining = true) {
        val t = transportOrExplain() ?: return@launchCore
        val code = linkOrCode.trim().substringAfterLast('/').substringBefore('?')
        val id = core.joinGroup(t, code)
        loadGroups()
        loadDetail(id)
    }

    private fun transportOrExplain(): SyncTransport? = transport ?: run {
        _state.update { it.copy(error = getApplication<Application>().getString(R.string.err_no_sync)) }
        null
    }

    private fun noteSynced(summary: SyncSummary) {
        _state.update { it.copy(updateRequired = false) }
        noteUnshared(summary)
    }

    /** Says once that groups stopped syncing because the server no longer has them. */
    private fun noteUnshared(summary: SyncSummary) {
        if (summary.unshared > 0u) {
            val n = summary.unshared.toInt()
            val text = getApplication<Application>().resources.getQuantityString(R.plurals.groups_unshared, n, n)
            _state.update { it.copy(error = text) }
        }
    }

    /** Background sync: offline or server trouble stays quiet until the next try. */
    private fun syncQuietly() {
        val t = transport ?: return
        viewModelScope.launch(Dispatchers.IO) {
            try {
                val summary = core.sync(t)
                noteSynced(summary)
                if (summary.pulled > 0u || summary.unshared > 0u) {
                    loadGroups()
                    _state.value.detail?.let { loadDetail(it.group.id) }
                }
            } catch (e: CoreException) {
                Log.i("DiBillSion", "background sync failed", e)
                // Unlike the rest this won't fix itself, so say it once; the banner stays.
                if (e.isUpdateRequired() && !_state.value.updateRequired) {
                    _state.update { it.copy(error = describe(e)) }
                }
            }
        }
    }

    fun closeGroup() {
        scanJob?.cancel()
        _state.update { it.copy(detail = null, scan = null) }
        refreshGroups()
    }

    fun addMember(name: String) = inGroup { core.addMember(it.group.id, name.trim()) }

    fun setMemberActive(id: String, active: Boolean) = inGroup { core.setMemberActive(id, active) }

    fun deleteMember(id: String) = inGroup { core.deleteMember(id) }

    fun deleteTransaction(id: String) = inGroup { core.deleteTransaction(id) }

    /** Adds [memberId] to, or removes them from, one item of a saved expense (ADR 0009). */
    fun setItemMember(transactionId: String, itemIndex: Int, memberId: String, included: Boolean) =
        inGroup { core.setItemMember(transactionId, itemIndex.toUInt(), memberId, included) }

    /**
     * Sets everyone's parts of one item at once (0 = not sharing it). Increases go first, so the
     * item is never left without anybody halfway through.
     */
    fun setItemParts(transactionId: String, itemIndex: Int, parts: Map<String, UInt>, current: Map<String, UInt>) =
        inGroup {
            val changes = parts.filter { (id, p) -> current[id] ?: 0u != p }.toList()
            val (up, down) = changes.partition { (id, p) -> p > (current[id] ?: 0u) }
            (up + down).forEach { (id, p) -> core.setItemParts(transactionId, itemIndex.toUInt(), id, p) }
        }

    /**
     * The same split for several items of one expense ([items]: index and item), e.g. the
     * whole receipt at once. Per item, increases go first as in [setItemParts].
     */
    fun setAllItemsParts(transactionId: String, items: List<Pair<Int, ItemDto>>, parts: Map<String, UInt>) =
        inGroup {
            for ((index, item) in items) {
                val current = item.shares.associate { it.memberId to (it.parts ?: 0u) }
                val wanted = (current.keys + parts.keys).associateWith { parts[it] ?: 0u }
                val changes = wanted.filter { (id, p) -> current[id] ?: 0u != p }.toList()
                val (up, down) = changes.partition { (id, p) -> p > (current[id] ?: 0u) }
                (up + down).forEach { (id, p) -> core.setItemParts(transactionId, index.toUInt(), id, p) }
            }
        }

    /** What each of [shares] comes to out of [totalMinor], exactly as the core splits it. */
    fun previewShares(totalMinor: Long, shares: List<ShareDto>): List<Long> = try {
        previewSplit(totalMinor, shares)
    } catch (_: CoreException) {
        emptyList()
    }

    /** Each share of [item] in its currency, as the core splits it; empty when it can't. */
    fun itemShares(item: ItemDto): List<Long> = try {
        previewSplit(item.totalMinor, item.shares)
    } catch (_: CoreException) {
        emptyList()
    }

    /** [amountMinor] paid by [payerId], split as [shares] (equal, parts, percentage or amounts). */
    fun addExpense(
        title: String,
        amountMinor: Long,
        currency: String,
        fxRate: String?,
        payerId: String,
        shares: List<ShareDto>,
        dateDays: Int,
    ) = inGroup { d ->
        core.saveTransaction(
            TransactionDto(
                id = null,
                groupId = d.group.id,
                kind = TransactionKindDto.EXPENSE,
                title = title.trim(),
                payerId = payerId,
                currency = currency,
                fxRate = fxRate,
                dateDays = dateDays,
                items = listOf(ItemDto(null, amountMinor, shares)),
                baseTotalMinor = null,
            ),
        )
    }

    /**
     * Reads the receipt photo at [uri] (camera or gallery) through the server (ADR 0008),
     * then opens the review screen with everyone on every item.
     */
    fun scanReceipt(uri: Uri) {
        val t = transportOrExplain() ?: return
        val d = _state.value.detail ?: return
        val app = getApplication<Application>()
        _state.update { it.copy(scan = ScanState.Reading) }
        scanJob?.cancel()
        scanJob = viewModelScope.launch {
            val outcome: Any = withContext(Dispatchers.IO) {
                try {
                    val photo = ReceiptImage.load(app, uri)
                    scannedPhoto = photo
                    core.scanReceipt(t, d.group.id, photo, "image/jpeg")
                } catch (e: CoreException) {
                    describe(e)
                } catch (e: IOException) {
                    Log.w("DiBillSion", "can't read image", e)
                    app.getString(R.string.err_image)
                } catch (e: SecurityException) {
                    Log.w("DiBillSion", "can't read image", e)
                    app.getString(R.string.err_image)
                }
            }
            when (outcome) {
                is com.dibillsion.core.ScannedReceiptDto -> {
                    val active = d.members.filter { it.active }
                    val draft = ReceiptDraft.from(
                        r = outcome,
                        exponent = exponentOf(outcome.currency) ?: d.exponent,
                        everyone = active.map { it.id }.toSet(),
                        payerId = d.meId?.takeIf { me -> active.any { it.id == me } } ?: active.firstOrNull()?.id,
                        today = today(),
                        untitled = app.getString(R.string.receipt),
                    )
                    _state.update { it.copy(scan = ScanState.Review(draft)) }
                }
                else -> _state.update { it.copy(scan = null, error = outcome as String) }
            }
        }
    }

    fun editReceipt(change: (ReceiptDraft) -> ReceiptDraft) = _state.update { s ->
        val review = s.scan as? ScanState.Review ?: return@update s
        s.copy(scan = ScanState.Review(change(review.draft)))
    }

    /** Leaves the scan: a reading in flight is dropped when it comes back. */
    fun closeScan() {
        scanJob?.cancel()
        scannedPhoto = null
        _state.update { it.copy(scan = null) }
    }

    /** Saves the reviewed receipt as one expense with an item per line. */
    fun saveReceipt() {
        val d = _state.value.detail ?: return
        val draft = (_state.value.scan as? ScanState.Review)?.draft ?: return
        val exponent = exponentOf(draft.currency) ?: return
        val payer = draft.payerId ?: return
        val foreign = draft.currency != d.group.baseCurrency
        val tx = TransactionDto(
            id = null,
            groupId = d.group.id,
            kind = TransactionKindDto.EXPENSE,
            title = draft.title.trim(),
            payerId = payer,
            currency = draft.currency,
            fxRate = if (foreign) Money.parseRate(draft.rate) else null,
            dateDays = draft.dateDays,
            items = draft.items(exponent, d.members.map { it.id }),
            baseTotalMinor = null,
        )
        // The draft stays open if saving fails, so nothing typed is lost.
        val photo = scannedPhoto
        inGroup {
            val id = core.saveTransaction(tx)
            photo?.let { core.setReceiptImage(id, it, "image/jpeg") }
            scannedPhoto = null
            _state.update { it.copy(scan = null) }
        }
    }

    /** A receipt photo: from this phone, else downloaded once from the server. Null if it can't be had. */
    suspend fun receiptImage(imageId: String): ImageBitmap? = withContext(Dispatchers.IO) {
        try {
            val image = core.receiptImageLocal(imageId) ?: transport?.let { core.receiptImage(it, imageId) }
            image?.bytes?.let { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() }
        } catch (e: CoreException) {
            Log.i("DiBillSion", "receipt photo unavailable", e)
            null
        }
    }

    /** What each member owes for the draft, summed over its items exactly as the core splits them. */
    fun receiptShares(draft: ReceiptDraft, memberOrder: List<String>): Map<String, Long> {
        val exponent = exponentOf(draft.currency) ?: return emptyMap()
        val totals = mutableMapOf<String, Long>()
        for (item in draft.items(exponent, memberOrder)) {
            val parts = try {
                previewSplit(item.totalMinor, item.shares)
            } catch (_: CoreException) {
                return emptyMap()
            }
            item.shares.zip(parts).forEach { (share, part) -> totals.merge(share.memberId, part, Long::plus) }
        }
        return totals
    }

    /** Records a suggested reimbursement as paid (a transfer in the base currency). */
    fun markPaid(fromId: String, toId: String, amountMinor: Long) = inGroup { d ->
        core.saveTransaction(
            TransactionDto(
                id = null,
                groupId = d.group.id,
                kind = TransactionKindDto.TRANSFER,
                title = "",
                payerId = fromId,
                currency = d.group.baseCurrency,
                fxRate = null,
                dateDays = today(),
                items = listOf(ItemDto(null, amountMinor, listOf(ShareDto(toId, null, amountMinor)))),
                baseTotalMinor = null,
            ),
        )
    }

    private fun today(): Int = LocalDate.now().toEpochDay().toInt()

    private fun loadDetail(groupId: String) {
        val group = core.groups().first { it.id == groupId }
        val detail = GroupDetail(
            group = group,
            members = core.members(groupId),
            transactions = core.transactions(groupId),
            balances = core.balances(groupId),
            exponent = currencyExponent(group.baseCurrency).toInt(),
            shared = core.isShared(groupId),
            summary = group.meId?.let { core.mySummary(groupId, it) },
        )
        _state.update { it.copy(detail = detail) }
    }

    /** Runs [block] against the open group, then reloads it. */
    private fun inGroup(block: (GroupDetail) -> Unit) = launchCore {
        val d = _state.value.detail ?: return@launchCore
        block(d)
        loadDetail(d.group.id)
        loadGroups() // the cards show my balance
        syncQuietly()
    }

    /** [joining]: a "not found" from the server means the invite, not a group. */
    private fun launchCore(joining: Boolean = false, block: () -> Unit) {
        viewModelScope.launch {
            val error = withContext(Dispatchers.IO) {
                try {
                    block()
                    null
                } catch (e: CoreException) {
                    describe(e, joining)
                }
            }
            if (error != null) _state.update { it.copy(error = error) }
        }
    }

    /** A message for the user in their language; English detail goes to the log only. */
    private fun describe(e: CoreException, joining: Boolean = false): String {
        val app = getApplication<Application>()
        if (e.isUpdateRequired()) _state.update { it.copy(updateRequired = true) }
        val res = when (e) {
            is CoreException.NotFound -> R.string.err_not_found
            is CoreException.UnknownCurrency -> return app.getString(R.string.err_unknown_currency, e.code)
            is CoreException.MissingRate -> R.string.error_rate
            is CoreException.InvalidRate -> R.string.err_invalid_rate
            is CoreException.UnknownMember -> R.string.err_unknown_member
            is CoreException.MemberInactive -> R.string.err_member_inactive
            is CoreException.MemberHasHistory -> R.string.err_member_has_history
            is CoreException.InvalidSplit -> R.string.err_invalid_split
            is CoreException.InvalidInput -> R.string.err_invalid_input
            is CoreException.Storage -> R.string.err_storage
            is CoreException.Offline -> R.string.err_offline
            is CoreException.Server -> when (e.code) {
                // Outside joining, a shared group the server doesn't have (e.g. after a move).
                "not_found" -> if (joining) R.string.err_invite_invalid else R.string.err_group_not_on_server
                "forbidden" -> R.string.err_forbidden
                "receipts_disabled" -> R.string.err_receipts_disabled
                "limit_reached" -> R.string.err_limit_reached
                "unreadable" -> R.string.err_unreadable
                "provider_failed" -> R.string.err_provider_failed
                "too_large" -> R.string.err_image
                "update_required" -> R.string.err_update_required
                else -> R.string.err_server
            }
        }
        Log.w("DiBillSion", "core error", e)
        return app.getString(res)
    }

    private fun CoreException.isUpdateRequired() = this is CoreException.Server && code == "update_required"

    override fun onCleared() {
        if (coreLazy.isInitialized()) core.close()
    }
}
