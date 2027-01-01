package app.ledgera.localization

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue
import kotlin.test.fail

/**
 * Guards the literal-string localization system:
 * - the three TSV catalogs parse, share keys and keep placeholders;
 * - every user-facing English literal in the main source folders has a catalog entry;
 * - errorText() hides raw engine diagnostics but translates known (and nested) messages.
 */
class LocalizationCoverageTest {
    private val moduleDir: File = generateSequence(File("").absoluteFile) { it.parentFile }
        .map { if (File(it, "src/commonMain").isDirectory) it else File(it, "kotlin/ledgera-ui") }
        .first { File(it, "src/commonMain").isDirectory }
    private val i18nDir = File(moduleDir, "src/commonMain/composeResources/files/i18n")
    private val english = parseLocalizationCatalog(File(i18nDir, "en.tsv").readBytes())
    private val russian = parseLocalizationCatalog(File(i18nDir, "ru.tsv").readBytes())
    private val kazakh = parseLocalizationCatalog(File(i18nDir, "kk.tsv").readBytes())
    private val catalogs = buildLocalizationCatalogs(english, russian, kazakh)

    @Test
    fun catalogsShareKeysAndPlaceholders() {
        assertEquals(emptySet(), missingLocalizationEntries(english, russian), "missing in ru.tsv")
        assertEquals(emptySet(), missingLocalizationEntries(english, kazakh), "missing in kk.tsv")
        assertEquals(emptySet(), russian.keys - english.keys, "extra keys in ru.tsv")
        assertEquals(emptySet(), kazakh.keys - english.keys, "extra keys in kk.tsv")
        // `{hidden}` stands for a value the person has no use for, such as an internal id: no text shows it.
        val placeholder = Regex("\\{(?!hidden)[A-Za-z_][A-Za-z0-9_]*}")
        for (key in english.keys) {
            val expected = placeholder.findAll(key).map { it.value }.sorted().toList()
            for ((name, catalog) in listOf("en" to english, "ru" to russian, "kk" to kazakh)) {
                assertFalse("{hidden" in catalog.getValue(key), "$name.tsv shows a hidden value of \"$key\"")
                val actual = placeholder.findAll(catalog.getValue(key)).map { it.value }.sorted().toList()
                assertEquals(expected, actual, "placeholders differ in $name.tsv for \"$key\"")
            }
        }
    }

    @Test
    fun everyUserFacingLiteralHasCatalogEntry() {
        val missing = sourceFiles()
            .flatMap { file -> kotlinStringLiterals(file.readText()).map { file to it } }
            .filter { (_, literal) -> looksUserFacing(literal.text) }
            .filterNot { (_, literal) -> literal.text in NON_UI_LITERALS }
            .filterNot { (_, literal) -> catalogs.contains(literal.text) }
            .map { (file, literal) -> "${file.relativeTo(moduleDir).invariantSeparatorsPath}:${literal.line}  \"${literal.text}\"" }
            .distinct()
        if (missing.isNotEmpty()) {
            fail(
                "English UI literals without an en.tsv entry (add them to en/ru/kk.tsv, " +
                    "or to NON_UI_LITERALS if they never reach the screen):\n" + missing.joinToString("\n"),
            )
        }
    }

    @Test
    fun errorTextHidesEngineDiagnosticsAndTranslatesKnownMessages() {
        val ru = AppLocalization(AppLanguage.RUSSIAN, "KZ", catalogs)
        val generic = ru.text("Unable to complete the request")

        assertEquals(generic, ru.errorText("SqliteError: database is locked"))
        assertEquals(generic, ru.errorText("Error: SqliteError: database is locked"))
        assertFalse(catalogs.contains("Something: else entirely"), "{scope}: {value} must not vouch for errors")

        assertEquals("Укажите сумму", ru.errorText("Amount is required"))
        assertEquals("Перевод не найден", ru.errorText("Transfer not found: 5"))
        assertEquals(
            "С: Дата должна соответствовать выбранному региональному формату",
            ru.errorText("From: Date must use the selected regional date format"),
        )
    }

    @Test
    fun commonRefusalsOfTheEngineAreExplained() {
        val ru = AppLocalization(AppLanguage.RUSSIAN, "KZ", catalogs)

        assertEquals("Сумма платежа больше остатка долга", ru.errorText("Payment amount exceeds remaining debt"))
        assertEquals("Кошелёк с названием «Kaspi» уже есть", ru.errorText("Wallet name already exists: Kaspi"))
        assertEquals(
            "Нет курса USD на 28.12.2026: добавьте его в настройках",
            ru.errorText("No currency rate for USD on 2026-12-28"),
        )
        assertEquals("Строка 5: кошелька №2 нет", ru.errorText("row 5: wallet not found (2)"))
        assertEquals(
            "Операции не импортированы. Строка 5: кошелька №2 нет",
            ru.errorText("Operations import contains validation errors: row 5: wallet not found (2)"),
        )
    }

    @Test
    fun aTechnicalCauseIsOnlyInTheDetails() {
        val ru = AppLocalization(AppLanguage.RUSSIAN, "KZ", catalogs)

        val damaged = "The file is damaged or is not a Ledgera backup\nrecords row 5 column 'id' must be text"
        assertEquals("Файл повреждён или это не резервная копия Ledgera", ru.errorText(damaged))
        assertEquals(damaged, ru.errorDetails(damaged))

        val row = "Operations import contains validation errors: row 5: invalid date '1/2'\nDate must use YYYY-MM-DD format"
        assertEquals("Операции не импортированы. Строка 5: неверное значение «1/2» в столбце date", ru.errorText(row))

        val unknown = "SqliteError: database is locked"
        assertEquals("Не удалось выполнить запрос.", ru.errorText(unknown))
        assertEquals(unknown, ru.errorDetails(unknown))

        assertEquals(null, ru.errorDetails("Wallet not found: 7"))
        assertEquals("Кошелёк не найден", ru.errorText("Wallet not found: 7"))
    }

    @Test
    fun theCheckOfTheDistributionStructureIsTranslated() {
        val ru = AppLocalization(AppLanguage.RUSSIAN, "KZ", catalogs)
        assertEquals(
            "Сумма процентов элементов: 40.00% (должно быть 100.00%)",
            ru.text("Sum of top-level item percentages is 40.00% (must be 100.00%)"),
        )
        assertEquals(
            "Сумма процентов подэлементов «Дом и быт»: 40.00% (должно быть 100.00%)",
            ru.text("Sum of subitem percentages for 'Дом и быт' is 40.00% (must be 100.00%)"),
        )
    }

    @Test
    fun templateCapturesThatAreCatalogEntriesAreTranslated() {
        val kk = AppLocalization(AppLanguage.KAZAKH, "KZ", catalogs)
        assertEquals("Операцияларға өту", kk.text("Switch to Operations"))
        assertEquals("Қате: Сома оң сан болуы керек", kk.text("Error: Amount must be a positive number"))
        assertEquals(kazakh.getValue("Edit transfer #{id}").replace("{id}", "7"), kk.text("Edit transfer #7"))
    }

    @Test
    fun warmedUpCatalogsTranslateTemplatesTheSame() {
        val cold = AppLocalization(AppLanguage.RUSSIAN, "KZ", catalogs.copy()).text("Transfer not found: 5")
        val warmed = catalogs.copy().also { it.warmUp() }
        assertEquals(cold, AppLocalization(AppLanguage.RUSSIAN, "KZ", warmed).text("Transfer not found: 5"))
        assertEquals("Перевод не найден", cold)
    }

    @Test
    fun regionFormattingDoesNotDependOnJvmLocale() {
        assertEquals("1\u00A0234,50", RegionFormatRuntime.formatDecimal(1234.5, region = "KZ"))
        assertEquals("1,234.50", RegionFormatRuntime.formatDecimal(1234.5, region = "US"))
        assertEquals("-1\u00A0234\u00A0567,0", RegionFormatRuntime.formatDecimal(-1234567.0, fractionDigits = 1, region = "RU"))
        assertEquals("999,99", RegionFormatRuntime.formatDecimal(999.99, region = "RU"))
        assertEquals("-0,1", RegionFormatRuntime.formatDecimal(-0.05, fractionDigits = 1, region = "RU"))
        assertEquals("0,00", RegionFormatRuntime.formatDecimal(-0.001, region = "RU"))
        assertEquals("12", RegionFormatRuntime.formatDecimal(12.4, fractionDigits = 0, region = "RU"))
        assertEquals("1\u00A0500,25", RegionFormatRuntime.localizeNumber("1500.25", region = "DE"))
        assertEquals("-12,345.6", RegionFormatRuntime.localizeNumber("-12345.6", region = "US"))
        assertEquals("100", RegionFormatRuntime.localizeNumber("100", region = "KZ"))
        assertEquals("+1\u00A0234,00 KZT", RegionFormatRuntime.localizeNumbersIn("+1234.00 KZT", region = "KZ"))
        assertEquals("↔ 10.00 USD", RegionFormatRuntime.localizeNumbersIn("↔ 10.00 USD", region = "US"))
        assertEquals("abc", RegionFormatRuntime.localizeNumber("abc", region = "DE"))
        assertTrue(RegionFormatRuntime.localizeNumber("1.5e3", region = "DE") == "1.5e3")
    }

    private fun sourceFiles(): List<File> =
        listOf("src/commonMain/kotlin", "src/jvmShared/kotlin", "src/desktopMain/kotlin", "src/androidMain/kotlin")
            .map { File(moduleDir, it) }
            .flatMap { root -> root.walkTopDown().filter { it.isFile && it.extension == "kt" && it.name != TIME_ZONE_TABLE }.toList() }

    private data class Literal(val line: Int, val text: String)

    /** Minimal Kotlin lexer: string literals with `$x`/`${...}` replaced by `{x}`; comments and chars skipped. */
    private fun kotlinStringLiterals(code: String): List<Literal> {
        val result = mutableListOf<Literal>()
        fun readString(start: Int): Pair<Int, String> {
            val triple = code.startsWith("\"\"\"", start)
            var i = start + if (triple) 3 else 1
            val text = StringBuilder()
            while (i < code.length) {
                if (triple && code.startsWith("\"\"\"", i)) return i + 3 to text.toString()
                val c = code[i]
                when {
                    !triple && c == '"' -> return i + 1 to text.toString()
                    !triple && c == '\\' -> {
                        val next = code[i + 1]
                        if (next == 'u') {
                            text.append(code.substring(i + 2, i + 6).toInt(16).toChar()); i += 6
                        } else {
                            text.append(
                                when (next) { 'n' -> '\n'; 't' -> '\t'; else -> next },
                            ); i += 2
                        }
                    }
                    c == '$' && code.getOrNull(i + 1) == '{' -> {
                        var depth = 1
                        var j = i + 2
                        while (j < code.length && depth > 0) {
                            when (code[j]) {
                                '"' -> { j = readString(j).first; continue }
                                '{' -> depth++
                                '}' -> depth--
                            }
                            j++
                        }
                        text.append("{x}"); i = j
                    }
                    c == '$' && (code.getOrNull(i + 1)?.let { it.isLetter() || it == '_' } == true) -> {
                        var j = i + 1
                        while (j < code.length && (code[j].isLetterOrDigit() || code[j] == '_')) j++
                        text.append("{x}"); i = j
                    }
                    else -> { text.append(c); i++ }
                }
            }
            return i to text.toString()
        }
        var i = 0
        while (i < code.length) {
            when {
                code.startsWith("//", i) -> i = code.indexOf('\n', i).let { if (it < 0) code.length else it }
                code.startsWith("/*", i) -> i = code.indexOf("*/", i) + 2
                code[i] == '\'' -> {
                    var j = i + 1
                    while (code[j] != '\'') j += if (code[j] == '\\') 2 else 1
                    i = j + 1
                }
                code[i] == '"' -> {
                    val line = code.substring(0, i).count { it == '\n' } + 1
                    val (end, text) = readString(i)
                    result += Literal(line, text)
                    i = end
                }
                else -> i++
            }
        }
        return result
    }

    private fun looksUserFacing(text: String): Boolean {
        if (text.length < 2 || !Regex("[A-Za-z]{2}").containsMatchIn(text)) return false
        if (Regex("[a-z_][a-z0-9_.:\\-/]*").matches(text)) return false // ids, codes, keys
        if (Regex("[A-Z0-9_]+").matches(text)) return false // constants
        if (Regex("[a-z]+[A-Z][A-Za-z]*").matches(text)) return false // camelCase
        if (Regex("[*.][\\w*.;]*").matches(text)) return false // file extensions and filters
        if (Regex("[yMd]+([./-][yMd]+)+").matches(text)) return false // date patterns
        return !text.startsWith("%")
    }

    private companion object {
        /** Nothing but names of time zones. */
        const val TIME_ZONE_TABLE = "TimeZoneCountries.kt"

        /** Literals that look like English text but never reach the screen untranslated. */
        val NON_UI_LITERALS = setOf(
            // A call of Windows.
            "GetUserDefaultGeoName",
            // The file windows of Android: failures that are logged by their type only, and a private name.
            "the document has no content", "the document cannot be written", "the document is not what was written", "file window failed: {x}", "export.{x}",
            // Names of secrets and of system stores on Android, and calls it never makes.
            "ledger.{x}", "person.{x}", "provider.{x}", "AndroidKeyStore", "AndroidCAStore", "AES/GCM/NoPadding",
            "There is one profile",
            // How the messages about an empty field end.
            " is required",
            // Where the source code is, and how the systems answer whether they animate.
            "https://github.com/36chubm54/Ledgera", "Windows", "Mac", "SystemParametersInfoW",
            // Ids of profiles, refused before anything is shown.
            "Invalid profile id",
            "profiles/{x}",
            // A known reason with its cause below it, see AppLocalization.errorDetails
            "Row {x} could not be read\n{x}", "{x}\n{x}",
            // Compose animation / lazy-list keys and engine identifiers
            "pie-sweep-{x}", "donut-offset-{x}", "income-bar-{x}", "expense-bar-{x}",
            "item-{x}", "group-{x}", "sub-{x}", "item_{x}", "sub_{x}", "fixed-item:{x}", "fixed-sub:{x}/{x}", "record:{x}", "transfer:{x}",
            "custom:{x}", "desktop-{x}-{x}", "report.{x}", "/native/{x}", "/icons/ledgera-{x}.png", ".probe", "--db-path",
            "#2acbb9", "\$.rates", "Ledgera.CurrencyProvider.", "LEDGERA_CURRENCY_PROVIDER_{x}_API_KEY",
            "Advapi32", "CredentialBlobSize", "CredentialBlob", "AllowSetForegroundWindow", "XTrayIconEmbeddedFrame",
            // The desktop theme for the tray menu, and its seam log
            "--session", "--timeout", "--dest", "org.freedesktop.portal.Desktop", "--object-path",
            "/org/freedesktop/portal/desktop", "--method", "org.freedesktop.portal.Settings.Read",
            "uint32 (\\d+)", "Ledgera: tray menu failed: {x}",
            // Android log lines
            "engine failed to open: {x}", "localization catalogs failed to load: {x}",
            // Updates: version of a build without the packaging property, helper file name, and release notes shown as they come from the channel
            "3.0.0-beta.2", "row ", "ledgera-update-helper.exe", "[update:", "[update:unsupported]", "• {x}",
            "/var/lib/dpkg/info", "{x}.list", "/usr/bin/pkexec", "/usr/bin/apt-get",
            // The JVM class archive of an installed build
            "ledgera.classArchive", "ledgera-[0-9a-f]+\\.jsa", "-XX:+AutoCreateSharedArchive", "-XX:SharedArchiveFile={x}",
            "bin/javaw.exe", "-cp", "app.ledgera.MainKt",
            // Secure-storage service label and per-user lock directories
            "Ledgera {x}", "Ledgera", "Library", "Application Support", "AppData", "Local", "ledgera-{x}", "{x}.new", "--label", "secret-tool: ",
            "SHA-256", "ledgera-backup.{x}",
            // Regex and date patterns
            "\\{([A-Za-z_][A-Za-z0-9_]*)\\}|%[-#+ 0,(]*\\d*(?:\\.\\d+)?[dfis]",
            "^\\[transfer:\\d+\\]\$", "[A-Za-z]{3}", "[A-Za-z0-9_. -]+", "custom:[a-z0-9][a-z0-9_-]{1,63}",
            // Engine statement title matcher in reports/ReportsScreen.kt; the title itself is translated
            // through the "Transaction statement ({period})" template.
            """^Transaction statement \((\d{4}-\d{2}-\d{2}) - (\d{4}-\d{2}-\d{2})\)$""",
            "MM/dd/yyyy", "dd/MM/yyyy",
            // Lookup keys and native names shown as-is
            "mandatory expense", "English", "Ctrl", "Alt", "Shift", "Meta",
            // Prefix checks on English notice/status sources (the shown text is translated separately)
            "Wallet created", "Wallet deleted", "Wallet deactivated", "Wallet profile saved", "Provider saved",
            "Environment", "Invalid", "Joined the group", "Connected to",
            // App-side secure-storage checks
            "secure storage", "Ledgera.Sync.GroupKey",
            "Ledgera.Cloud.DeviceToken", "Ledgera.Ledger.", "Ledgera.Person.",
            "Secure storage refused to remove the credential (exit {x})",
            // Fragments of notices assembled from catalog templates
            "{x}. Skipped {x} rows", "{x}. Skipped {x} rows. First error: {x}",
            "{x}. Skipped {x} unsupported linked records",
            // Developer diagnostics: catalog parser, hotkey self-check, traces, native loading
            "Invalid localization row {x}: expected a tab separator", "Invalid localization row {x}: empty source text",
            "Duplicate localization source in row {x}",
            "Ledgera: localization catalogs failed to load, falling back to English: {x}",
            "Ledgera: {x}", "Invalid ledgera.profile: {x}",
            "{x} while handling {x} in a dialog", "{x} is not available in the current state", "{x} while handling {x}",
            "ShortcutFocusTracker is not provided", "ShortcutController is not provided",
            "Conflicting shortcut bindings: {x}", "Shortcut bindings must allow at least one input kind",
            "no duplicate strokes", "all shortcut ids are registered", "missing: {x}", "binding:{x}:{x}",
            "not resolved in {x} with {x}", "only explicitly allowed commands run in modals",
            "Ctrl+I/Ctrl+E remain available", "help lists global and active-tab commands only",
            "destructive and printable shortcuts blocked; navigation and operation creation allowed",
            "Ctrl+G works with any focused input", "Ctrl+R/Ctrl+T work in text and date fields",
            "Distribution arrows work only outside inputs and modals", "Ctrl+Shift+L cycles the language outside dialogs",
            "Native Rust library not found in resources: {x}", "Unsupported provider credential: {x}",
            "# Ledgera hotkey trace started {x}", "key={x}", "stroke={x}", "section={x}", "modal={x}",
            "scope={x}", "input={x}", "binding={x}", "handled={x}", "handledBy={x}", "failure={x}",
        )
    }
}
