package app.ledgera.settings

import app.ledgera.ui.SaveTarget
import app.ledgera.model.AutomaticBackup
import app.ledgera.bridge.SettingsEngine
import app.ledgera.model.money
import app.ledgera.lock.BackupSecretException
import app.ledgera.model.AuditFinding
import app.ledgera.model.FullBackupResult
import app.ledgera.model.CreateWalletRequest
import app.ledgera.model.CurrencyProviderDefinitionRequest
import app.ledgera.model.CurrencyProviderSetting
import app.ledgera.model.CurrencyProviderStatus
import app.ledgera.model.CurrencyProviderTestRequest
import app.ledgera.model.CurrencyProviderTestResult
import app.ledgera.model.CurrencyRefreshRequest
import app.ledgera.model.CurrencyRefreshResult
import app.ledgera.model.WalletDeleteResult
import app.ledgera.model.WalletSettingsItem
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers

class SettingsViewModelTest {
    @Test
    fun refreshLoadsWallets() {
        val engine = FakeSettingsEngine()
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()

        assertEquals(1, viewModel.state.value.wallets.size)
        assertEquals("Cash", viewModel.state.value.wallets.single().name)
        assertEquals("KZT", viewModel.state.value.baseCurrency)
        assertEquals(0, engine.auditCalls)
    }

    @Test
    fun providerCheckKeepsTheEngineProblemsForTheCheckedForm() {
        val engine = FakeSettingsEngine()
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        val request = CurrencyProviderDefinitionRequest(
            providerId = "custom:lan",
            displayName = "LAN",
            endpoint = "https://192.168.1.10/rates",
            currencyPath = "$.rates",
            ratePath = "$.rates",
            responseBaseCurrency = "USD",
        )

        viewModel.checkCurrencyProvider(request)

        assertEquals(listOf(request), engine.checkedProviders)
        assertEquals(
            ProviderDefinitionCheck(request, listOf("Provider endpoint cannot target a private or loopback address")),
            viewModel.state.value.providerDefinitionCheck,
        )
    }

    @Test
    fun aProtectedBackupAsksForItsPasswordOnceForPreviewAndRestore() {
        val engine = FakeSettingsEngine()
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.previewBackup("copy.ledgera")
        assertEquals("copy.ledgera", viewModel.state.value.protectedBackup)
        assertEquals(null, viewModel.state.value.backupSecretError)
        viewModel.previewBackup("copy.ledgera", "guess")
        assertEquals("Wrong password or recovery key. One mistyped character is enough: compare it with what you saved", viewModel.state.value.backupSecretError)
        assertEquals(null, viewModel.state.value.backupPreview)
        viewModel.previewBackup("copy.ledgera", "password")
        assertEquals(null, viewModel.state.value.protectedBackup)
        assertEquals("copy.ledgera", viewModel.state.value.backupPath)
        viewModel.restoreBackup()
        assertEquals("copy.ledgera" to "password", engine.restored)

        viewModel.exportBackup("copy.ledgera", "password")
        assertEquals("copy.ledgera" to "password", engine.exported)
    }

    @Test
    fun aCopyMadeBeforeReplacementIsSavedToAFile() {
        val copy = AutomaticBackup("/inside/ledgera-before-sync-1.json", madeAt = 1, protected = false)
        val engine = FakeSettingsEngine().apply { copies = listOf(copy) }
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.readAutomaticBackups()
        assertEquals(listOf(copy), viewModel.state.value.automaticBackups)
        var delivered = 0
        viewModel.saveAutomaticBackup(copy, SaveTarget("/private/copy", shownAs = "copy.json", deliver = { delivered++ }))
        assertEquals(copy.path to "/private/copy", engine.savedCopy)
        assertEquals(1, delivered)
        assertEquals("The copy was saved to copy.json", viewModel.state.value.notice)
    }

    @Test
    fun olderRefreshDoesNotOverwriteNewerOne() {
        val engine = FakeSettingsEngine()
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))
        viewModel.refresh()
        val gate = CompletableDeferred<Unit>()
        engine.listGate = gate
        viewModel.refresh()
        engine.listGate = null
        engine.wallets += walletSettingsItem(
            id = 2,
            name = "Card",
            initialBalance = "0",
            balance = "0",
            system = false,
        )

        viewModel.refresh()
        gate.complete(Unit)

        assertEquals(listOf("Cash", "Card"), viewModel.state.value.wallets.map { it.name })
        assertEquals(false, viewModel.state.value.loading)
    }

    @Test
    fun providerTestEndsLoadingWhenSecureStorageFails() {
        val engine = FakeSettingsEngine(credentialError = IllegalStateException("Keychain is locked"))
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.testCurrencyProvider(providerTestRequest())

        assertEquals(false, viewModel.state.value.loading)
        assertEquals("Keychain is locked", viewModel.state.value.error)
    }

    @Test
    fun providerTestDiagnosticStaysVisibleAfterReload() {
        val engine = FakeSettingsEngine(providerDiagnostic = "HTTP 401")
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.testCurrencyProvider(providerTestRequest())

        assertEquals(false, viewModel.state.value.loading)
        assertEquals("The rates could not be loaded\nHTTP 401", viewModel.state.value.error)
        assertEquals("Provider test failed", viewModel.state.value.notice)
    }

    @Test
    fun failedManualRateRefreshIsShownNotThrown() {
        val engine = FakeSettingsEngine()
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        // The fake engine has no refresh: the failure must reach the state, not the dispatcher.
        viewModel.refreshCurrencyRates()

        assertEquals(false, viewModel.state.value.loading)
        assertEquals(true, viewModel.state.value.error != null)
    }

    @Test
    fun everyRateProviderGetsOnlyItsOwnKey() {
        val engine = FakeSettingsEngine()
        engine.providerSettings = listOf(
            CurrencyProviderSetting("exchange_rate", "primary", true, false, "configured", "never", "", ""),
            CurrencyProviderSetting("custom:rates", "fallback", false, true, "configured", "never", "", ""),
        )

        SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined)).refreshCurrencyRates()

        val request = engine.refreshRequests.single()
        assertEquals("secret of exchange_rate", request.apiKey)
        assertEquals("secret of custom:rates", request.fallbackApiKey)
    }

    @Test
    fun aRefreshWithoutNetworkDoesNotKeepTheRatesOffTheNetwork() {
        val engine = FakeSettingsEngine()
        // What the last refresh chose, with nothing set by the person.
        engine.providerStatuses = listOf("nbk", "exchange_rate", "static").map {
            CurrencyProviderStatus(it, configured = true, selected = it == "static", lastStatus = "success", diagnostic = "")
        }

        SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined)).refreshCurrencyRates()

        val request = engine.refreshRequests.single()
        assertEquals("nbk" to "exchange_rate", request.primaryProvider to request.fallbackProvider)
    }

    @Test
    fun createWalletRejectsBlankNameBeforeEngineCall() {
        val engine = FakeSettingsEngine()
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.createWallet(validWalletRequest(name = " "))

        assertEquals("Wallet name is required", viewModel.state.value.error)
        assertEquals(0, engine.createCalls)
    }

    @Test
    fun createWalletRejectsNegativeInitialBalanceBeforeEngineCall() {
        val engine = FakeSettingsEngine()
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.createWallet(validWalletRequest(initialBalance = "-1"))

        assertEquals("Initial balance must be zero or a positive number", viewModel.state.value.error)
        assertEquals(0, engine.createCalls)
    }

    @Test
    fun createWalletAllowsNonBaseCurrency() {
        val engine = FakeSettingsEngine(wallets = mutableListOf())
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.createWallet(validWalletRequest(currency = "USD"))

        assertEquals(null, viewModel.state.value.error)
        assertEquals(1, engine.createCalls)
        assertEquals(listOf("Savings"), viewModel.state.value.wallets.map { it.name })
    }

    @Test
    fun createWalletSuccessRefreshesWalletsAndShowsNotice() {
        val engine = FakeSettingsEngine(wallets = mutableListOf())
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.createWallet(validWalletRequest())

        assertEquals(1, engine.createCalls)
        assertEquals("Wallet created", viewModel.state.value.notice)
        assertEquals(listOf("Savings"), viewModel.state.value.wallets.map { it.name })
    }

    @Test
    fun createWalletEngineErrorSurfacesInState() {
        val engine = FakeSettingsEngine(createError = IllegalStateException("storage failed"))
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.createWallet(validWalletRequest())

        assertEquals("storage failed", viewModel.state.value.error)
        assertEquals(null, viewModel.state.value.notice)
    }

    @Test
    fun deleteWalletRejectsInvalidIdBeforeEngineCall() {
        val engine = FakeSettingsEngine()
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.deleteWallet(0)

        assertEquals("Wallet is required", viewModel.state.value.error)
        assertEquals(0, engine.deleteCalls)
    }

    @Test
    fun deleteWalletHardSuccessRefreshesWalletsAndShowsNotice() {
        val engine = FakeSettingsEngine(
            wallets = mutableListOf(walletSettingsItem(system = false, balance = "0.00")),
            deleteAction = "hard_deleted",
        )
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.deleteWallet(1)

        assertEquals(1, engine.deleteCalls)
        assertEquals("Wallet deleted", viewModel.state.value.notice)
        assertEquals(emptyList(), viewModel.state.value.wallets)
    }

    @Test
    fun deleteWalletSoftSuccessRefreshesWalletsAndShowsNotice() {
        val engine = FakeSettingsEngine(
            wallets = mutableListOf(walletSettingsItem(system = false, balance = "0.00")),
            deleteAction = "soft_deleted",
        )
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.deleteWallet(1)

        assertEquals("Wallet deactivated", viewModel.state.value.notice)
        assertEquals(false, viewModel.state.value.wallets.single().active)
    }

    @Test
    fun deleteWalletEngineErrorSurfacesAndKeepsWalletList() {
        val engine = FakeSettingsEngine(deleteError = IllegalStateException("non-zero balance"))
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.deleteWallet(1)

        assertEquals("non-zero balance", viewModel.state.value.error)
        assertEquals(listOf("Cash"), viewModel.state.value.wallets.map { it.name })
        assertEquals(null, viewModel.state.value.notice)
    }

    @Test
    fun runAuditSuccessStoresFindingsSummaryAndShowsNotice() {
        val engine = FakeSettingsEngine(
            auditFindings = listOf(
                auditFinding("amount_consistency", "error"),
                auditFinding("date_validity", "warning"),
                auditFinding("tag_integrity", "ok"),
            )
        )
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.runAudit()

        assertEquals(1, engine.auditCalls)
        assertEquals(3, viewModel.state.value.auditFindings.size)
        assertEquals(1, viewModel.state.value.auditSummary?.errors)
        assertEquals(1, viewModel.state.value.auditSummary?.warnings)
        assertEquals(1, viewModel.state.value.auditSummary?.ok)
        assertEquals(3, viewModel.state.value.auditSummary?.total)
        assertEquals("Audit completed: 1 errors, 1 warnings", viewModel.state.value.notice)
    }

    @Test
    fun runAuditEngineErrorSurfacesAndKeepsWalletList() {
        val engine = FakeSettingsEngine(auditError = IllegalStateException("audit failed"))
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.runAudit()

        assertEquals("audit failed", viewModel.state.value.error)
        assertEquals(false, viewModel.state.value.auditRunning)
        assertEquals(listOf("Cash"), viewModel.state.value.wallets.map { it.name })
        assertEquals(null, viewModel.state.value.notice)
    }

    @Test
    fun refreshDoesNotAutoRunAudit() {
        val engine = FakeSettingsEngine(auditFindings = listOf(auditFinding("tag_integrity", "ok")))
        val viewModel = SettingsViewModel(engine, CoroutineScope(Dispatchers.Unconfined))

        viewModel.refresh()
        viewModel.refresh()

        assertEquals(0, engine.auditCalls)
        assertEquals(emptyList(), viewModel.state.value.auditFindings)
        assertEquals(null, viewModel.state.value.auditSummary)
    }
}

private class FakeSettingsEngine(
    val wallets: MutableList<WalletSettingsItem> = mutableListOf(walletSettingsItem()),
    private val createError: Throwable? = null,
    private val deleteError: Throwable? = null,
    private val deleteAction: String = "hard_deleted",
    private val auditFindings: List<AuditFinding> = emptyList(),
    private val auditError: Throwable? = null,
    private val credentialError: Throwable? = null,
    private val providerDiagnostic: String = "",
) : SettingsEngine {
    var restored: Pair<String, String?>? = null
    var exported: Pair<String, String?>? = null
    var copies = emptyList<AutomaticBackup>()
    var savedCopy: Pair<String, String>? = null

    override suspend fun automaticBackups(): List<AutomaticBackup> = copies

    override suspend fun saveAutomaticBackup(path: String, target: String) {
        savedCopy = path to target
    }

    override suspend fun previewFullBackup(path: String, secret: String?): FullBackupResult {
        if (secret != "password") throw BackupSecretException(wrong = secret != null)
        return backup(path)
    }

    override suspend fun importFullBackup(path: String, secret: String?): FullBackupResult {
        restored = path to secret
        return backup(path)
    }

    override suspend fun exportFullBackup(path: String, password: String?): FullBackupResult {
        exported = path to password
        return backup(path)
    }

    private fun backup(path: String) = FullBackupResult(path, 1, 0, 0, 0, 0, 0, 0, "sum", 0)

    override suspend fun resolveCurrencyProviderCredential(providerId: String): String {
        credentialError?.let { throw it }
        return "secret of $providerId"
    }

    var providerSettings = emptyList<CurrencyProviderSetting>()
    var providerStatuses = emptyList<CurrencyProviderStatus>()
    val refreshRequests = mutableListOf<CurrencyRefreshRequest>()

    override suspend fun currencyProviderSettings(): List<CurrencyProviderSetting> = providerSettings

    override suspend fun currencyProviderStatuses(): List<CurrencyProviderStatus> = providerStatuses

    override suspend fun refreshCurrencyRates(request: CurrencyRefreshRequest): CurrencyRefreshResult {
        refreshRequests += request
        error("no refresh here")
    }

    override suspend fun testCurrencyProvider(request: CurrencyProviderTestRequest): CurrencyProviderTestResult =
        CurrencyProviderTestResult(
            providerId = request.providerId,
            status = "failed",
            ratesCount = 0,
            effectiveDate = request.effectiveDate,
            diagnostic = providerDiagnostic,
            activated = false,
        )

    var createCalls = 0
    var deleteCalls = 0
    var auditCalls = 0

    override suspend fun baseCurrency(): String = "KZT"

    val checkedProviders = mutableListOf<CurrencyProviderDefinitionRequest>()

    override suspend fun checkCurrencyProviderDefinition(request: CurrencyProviderDefinitionRequest): List<String> {
        checkedProviders += request
        return if (request.endpoint.contains("192.168.")) {
            listOf("Provider endpoint cannot target a private or loopback address")
        } else {
            emptyList()
        }
    }

    var listGate: CompletableDeferred<Unit>? = null

    override suspend fun listWalletsForSettings(): List<WalletSettingsItem> {
        val snapshot = wallets.toList()
        listGate?.await()
        return snapshot
    }

    override suspend fun createWallet(request: CreateWalletRequest): WalletSettingsItem {
        createError?.let { throw it }
        createCalls += 1
        val wallet = walletSettingsItem(
            id = (wallets.maxOfOrNull { it.id } ?: 0) + 1,
            name = request.name,
            initialBalance = request.initialBalance,
            balance = request.initialBalance,
            allowNegative = request.allowNegative,
        )
        wallets += wallet
        return wallet
    }

    override suspend fun deleteWallet(walletId: Long): WalletDeleteResult {
        deleteError?.let { throw it }
        deleteCalls += 1
        val existing = wallets.first { it.id == walletId }
        if (deleteAction == "hard_deleted") {
            wallets.removeIf { it.id == walletId }
        } else {
            val index = wallets.indexOfFirst { it.id == walletId }
            wallets[index] = existing.copy(active = false)
        }
        return WalletDeleteResult(walletId, deleteAction)
    }

    override suspend fun runAudit(): List<AuditFinding> {
        auditError?.let { throw it }
        auditCalls += 1
        return auditFindings
    }
}

private fun auditFinding(check: String, severity: String) = AuditFinding(
    check = check,
    severity = severity,
    message = "$check message",
    entity = "id=1",
)

private fun validWalletRequest(
    name: String = "Savings",
    currency: String = "KZT",
    initialBalance: String = "0",
    allowNegative: Boolean = false,
) = CreateWalletRequest(
    name = name,
    currency = currency,
    initialBalance = initialBalance,
    allowNegative = allowNegative,
)

private fun walletSettingsItem(
    id: Long = 1,
    name: String = "Cash",
    currency: String = "KZT",
    initialBalance: String = "100.00",
    balance: String = "100.00",
    system: Boolean = true,
    allowNegative: Boolean = false,
    active: Boolean = true,
) = WalletSettingsItem(
    id = id,
    name = name,
    currency = currency,
    initialBalance = money(initialBalance, currency),
    balance = money(balance, currency),
    system = system,
    allowNegative = allowNegative,
    active = active,
)

private fun providerTestRequest() = CurrencyProviderTestRequest(
    providerId = "exchange_rate",
    baseCurrency = "KZT",
    effectiveDate = "2026-12-01",
    testedAt = "2026-12-01T00:00:00Z",
)
