package app.ledgera.localization

import app.ledgera.validation.DateValidation
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.Text as MaterialText
import androidx.compose.runtime.Composable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextLayoutResult
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.TextUnit
import app.ledgera.ui.ErrorDetailsButton

enum class AppLanguage(val code: String, val nativeName: String) {
    RUSSIAN("ru", "Русский"),
    ENGLISH("en", "English"),
    KAZAKH("kk", "Қазақша");

    /** The language the global language shortcut switches to; wraps around after the last entry. */
    fun next(): AppLanguage = entries[(ordinal + 1) % entries.size]

    companion object {
        fun fromCode(code: String?): AppLanguage = entries.firstOrNull {
            it.code.equals(code?.substringBefore('-'), ignoreCase = true)
        } ?: RUSSIAN
    }
}

data class LocalizationCatalogs(
    val byLanguage: Map<AppLanguage, Map<String, String>> = emptyMap(),
) {
    fun translate(source: String, language: AppLanguage): String {
        val selected = byLanguage[language].orEmpty()
        selected[source]?.let { return it }
        val russian = byLanguage[AppLanguage.RUSSIAN].orEmpty()
        russian[source]?.let { return it }

        for (parsed in parsedTemplates) {
            val template = parsed.template
            val values = matchParsedTemplate(parsed, source) ?: continue
            val translated = selected[template] ?: russian[template] ?: continue
            // A captured value that is itself a catalog entry (a nested validation message,
            // a section name, an action label) is translated too, and so is one that fills a template
            // (`row 5: wallet not found (2)`); anything else stays verbatim.
            // A wallet's name is the person's own words: "Cash" is not a label to translate.
            val localizedValues = values.mapValues { (token, value) ->
                if (token == WALLET_TOKEN && value != DEFAULT_WALLET_NAME) return@mapValues value
                // The engine writes dates as it stores them.
                if (token == DATE_TOKEN && STORED_DATE.matches(value)) return@mapValues DateValidation.formatForDisplay(value)
                selected[value] ?: russian[value]
                    ?: if (':' in value && contains(value)) translate(value, language) else value
            }
            return renderTemplate(translated, localizedValues)
        }
        return source
    }

    /** [templatesBySpecificity] with their tokens found once, so a lookup runs no regex per template. */
    private val parsedTemplates: List<ParsedTemplate> by lazy { templatesBySpecificity.map(::parseTemplate) }

    /** Builds the template index now (call off the UI thread) instead of on the first untranslated text. */
    fun warmUp() { parsedTemplates.size }

    /** English templates, most fixed wording first, so `From: {error}` wins over `{scope}: {value}`. */
    private val templatesBySpecificity: List<String> by lazy {
        byLanguage[AppLanguage.ENGLISH].orEmpty().keys
            .filter { TEMPLATE_TOKEN.containsMatchIn(it) }
            .sortedByDescending { TEMPLATE_TOKEN.replace(it, "").count(Char::isLetter) }
    }

    /**
     * True when [source] is a catalog entry or fills a *specific* catalog template.
     *
     * Generic templates whose fixed text has fewer than [MIN_TEMPLATE_LETTERS] letters
     * (for example `{scope}: {value}` or `{start} -> {end} · {status}`) match almost any
     * string, so they never vouch for a message: otherwise raw engine diagnostics such as
     * `Transfer not found: 5` would pass through [AppLocalization.errorText].
     */
    fun contains(source: String): Boolean = contains(source, depth = 0)

    private fun contains(source: String, depth: Int): Boolean {
        if (byLanguage.values.any { source in it.keys }) return true
        if (depth > 1) return false
        return templatesBySpecificity.any { template ->
            if (!isSpecificTemplate(template)) return@any false
            val values = matchTemplate(template, source) ?: return@any false
            // A filled-in value must be a known message or a plain value (id, amount, date, name);
            // `Error: SqliteError: ...` must not pass just because `Error: {message}` exists.
            values.all { (token, value) ->
                token == WALLET_TOKEN || isPlainTemplateValue(value) || contains(value, depth + 1)
            }
        }
    }

    companion object {
        val Empty = LocalizationCatalogs()
        const val MIN_TEMPLATE_LETTERS = 2
        private const val MAX_PLAIN_VALUE_LENGTH = 64

        /** `{wallet}` in a template holds a wallet's name, whatever characters and length it has. */
        private const val WALLET_TOKEN = "wallet"
        private const val DATE_TOKEN = "date"
        private val STORED_DATE = Regex("""\d{4}-\d{2}-\d{2}""")

        /** The name the engine gives the first wallet; it is shown in the user's language. */
        internal const val DEFAULT_WALLET_NAME = "Main Wallet"

        private fun isPlainTemplateValue(value: String): Boolean =
            value.length <= MAX_PLAIN_VALUE_LENGTH && ':' !in value && '\n' !in value
    }
}

/** True when [template] has placeholders and enough fixed wording to identify one message. */
fun isSpecificTemplate(template: String): Boolean {
    if (!TEMPLATE_TOKEN.containsMatchIn(template)) return false
    val fixed = TEMPLATE_TOKEN.replace(template.replace("%%", "%"), "")
    return fixed.count(Char::isLetter) >= LocalizationCatalogs.MIN_TEMPLATE_LETTERS
}

/** True when [source] equals a catalog key or fills one of its templates (generic ones included). */
fun LocalizationCatalogs.covers(source: String): Boolean {
    val english = byLanguage[AppLanguage.ENGLISH].orEmpty()
    return source in english || english.keys.any { matchTemplate(it, source) != null }
}

// Android's regex engine, unlike the JVM's, refuses a closing brace that is not escaped.
private val TEMPLATE_TOKEN = Regex("\\{([A-Za-z_][A-Za-z0-9_]*)\\}|%[-#+ 0,(]*\\d*(?:\\.\\d+)?[dfis]")

internal class ParsedTemplate(val template: String, val normalized: String, val tokens: List<MatchResult>)

private fun parseTemplate(template: String): ParsedTemplate {
    val normalized = template.replace("%%", "%")
    return ParsedTemplate(template, normalized, TEMPLATE_TOKEN.findAll(normalized).toList())
}

private fun matchTemplate(template: String, value: String): Map<String, String>? {
    if (!TEMPLATE_TOKEN.containsMatchIn(template)) return null
    return matchParsedTemplate(parseTemplate(template), value)
}

private fun matchParsedTemplate(parsed: ParsedTemplate, value: String): Map<String, String>? {
    val normalized = parsed.normalized
    val tokens = parsed.tokens
    if (tokens.isEmpty()) return null
    val captures = linkedMapOf<String, String>()
    var templateOffset = 0
    var valueOffset = 0
    tokens.forEachIndexed { index, token ->
        val fixedPrefix = normalized.substring(templateOffset, token.range.first)
        if (!value.startsWith(fixedPrefix, valueOffset)) return null
        valueOffset += fixedPrefix.length

        val nextOffset = token.range.last + 1
        val nextToken = tokens.getOrNull(index + 1)
        val fixedSuffix = normalized.substring(nextOffset, nextToken?.range?.first ?: normalized.length)
        val captureEnd = when {
            // The last value runs up to the closing words, even when it holds them too (a quote in a name).
            nextToken == null -> value.length - fixedSuffix.length
            fixedSuffix.isEmpty() -> value.length
            else -> value.indexOf(fixedSuffix, valueOffset)
        }
        if (captureEnd < valueOffset) return null
        val tokenName = token.groupValues[1].ifEmpty { "_${captures.size}" }
        captures[tokenName] = value.substring(valueOffset, captureEnd)
        valueOffset = captureEnd
        templateOffset = nextOffset
    }
    val trailing = normalized.substring(templateOffset)
    if (!value.startsWith(trailing, valueOffset) || valueOffset + trailing.length != value.length) return null
    return captures
}

private fun renderTemplate(template: String, values: Map<String, String>): String {
    var positionalIndex = 0
    return TEMPLATE_TOKEN.replace(template) { token ->
        val name = token.groupValues[1].ifEmpty { "_${positionalIndex++}" }
        values[name] ?: token.value
    }
}

data class AppLocalization(
    val language: AppLanguage,
    val region: String,
    val catalogs: LocalizationCatalogs = LocalizationCatalogs.Empty,
) {
    fun text(source: String): String {
        val builtIn = BUILT_IN_LABELS[source.trim().lowercase()]
        return catalogs.translate(builtIn ?: source, language)
    }

    /**
     * Display name for names the engine itself writes into the database (the default wallet and
     * debt, loan and commission operation categories). User-chosen names are returned unchanged.
     */
    fun systemName(value: String): String =
        when {
            value in SYSTEM_DATA_NAMES -> catalogs.translate(value, language)
            // The wallet of a device that merged its ledger with another one: "Main Wallet (Laptop)".
            value.startsWith(OWN_MAIN_WALLET) && value.endsWith(")") ->
                catalogs.translate(LocalizationCatalogs.DEFAULT_WALLET_NAME, language) + value.removePrefix(LocalizationCatalogs.DEFAULT_WALLET_NAME)
            else -> value
        }

    /**
     * The category behind a name typed as [systemName] shows it. One of [known] categories wins: the
     * person may have named their own the same.
     */
    fun storedCategory(shown: String, known: Collection<String>): String =
        if (shown in known) shown
        else SYSTEM_CATEGORIES.firstOrNull { systemName(it) == shown } ?: shown

    /**
     * The reason of a refusal in the user's language. Only the first line of [source] is for the
     * person: the engine puts the technical cause below it, see [errorDetails].
     */
    fun errorText(source: String): String =
        catalogs.translate(knownReason(source) ?: "Unable to complete the request", language)

    /** What [errorText] leaves out: the technical cause, or all of an unknown failure. Null when nothing is. */
    fun errorDetails(source: String): String? = source.takeIf { knownReason(it) != it }

    /** Whether [errorText] can name the reason of [source]. */
    fun knowsReason(source: String): Boolean = knownReason(source) != null

    private fun knownReason(source: String): String? =
        listOf(source, source.substringBefore('\n')).firstOrNull(catalogs::contains)

    private companion object {
        const val OWN_MAIN_WALLET = "${LocalizationCatalogs.DEFAULT_WALLET_NAME} ("

        val SYSTEM_CATEGORIES = setOf("Debt", "Loan", "Debt payment", "Loan payment", "Commission", "Mandatory")
        val SYSTEM_DATA_NAMES = SYSTEM_CATEGORIES + LocalizationCatalogs.DEFAULT_WALLET_NAME

        val BUILT_IN_LABELS = mapOf(
            "income" to "Income",
            "expense" to "Expense",
            "category" to "Category",
            "tag" to "Tag",
            "mandatory_expense" to "Mandatory",
            "mandatory expense" to "Mandatory",
            "transfer" to "Transfer",
            "debt" to "Debt",
            "loan" to "Loan",
            "open" to "Open",
            "closed" to "Closed",
            "payment" to "Payment",
            "writeoff" to "Write off",
            "write-off" to "Write off",
            "active" to "Active",
            "inactive" to "Inactive",
            "pending" to "Pending",
            "success" to "Success",
            "failed" to "Failed",
            "on_track" to "On track",
            "overpace" to "Over pace",
            "overspent" to "Overspent",
            "future" to "Future",
            "expired" to "Expired",
            "bank" to "Bank",
            "crypto" to "Crypto",
            "cash" to "Cash",
            "other" to "Other",
        )
    }
}

/** [AppLocalization.systemName] for the current composition. */
@Composable
fun String.systemDisplayName(): String = LocalAppLocalization.current.systemName(this)

data class RegionOption(val code: String, val displayName: String)

val LocalAppLocalization = staticCompositionLocalOf {
    AppLocalization(AppLanguage.ENGLISH, "KZ")
}

/** Loads a tab-separated literal-string catalog and rejects malformed or duplicate entries. */
fun parseLocalizationCatalog(bytes: ByteArray): Map<String, String> {
    val result = linkedMapOf<String, String>()
    bytes.decodeToString().lineSequence().forEachIndexed { index, raw ->
        val line = raw.trimEnd('\r')
        if (line.isBlank() || line.startsWith('#')) return@forEachIndexed
        val separator = line.indexOf('\t')
        require(separator > 0) { "Invalid localization row ${index + 1}: expected a tab separator" }
        val source = unescapeLocalization(line.substring(0, separator))
        val translated = unescapeLocalization(line.substring(separator + 1))
        require(source.isNotEmpty()) { "Invalid localization row ${index + 1}: empty source text" }
        require(source !in result) { "Duplicate localization source in row ${index + 1}" }
        result[source] = translated
    }
    return result
}

fun buildLocalizationCatalogs(
    english: Map<String, String>,
    russian: Map<String, String>,
    kazakh: Map<String, String>,
): LocalizationCatalogs = LocalizationCatalogs(
    mapOf(
        AppLanguage.ENGLISH to english,
        AppLanguage.RUSSIAN to russian,
        AppLanguage.KAZAKH to kazakh,
    ),
)

fun missingLocalizationEntries(
    english: Map<String, String>,
    translation: Map<String, String>,
): Set<String> = english.keys - translation.keys

private fun unescapeLocalization(value: String): String = buildString(value.length) {
    var index = 0
    while (index < value.length) {
        if (value[index] == '\\' && index + 1 < value.length) {
            when (value[index + 1]) {
                'n' -> append('\n')
                't' -> append('\t')
                'r' -> append('\r')
                '\\' -> append('\\')
                else -> {
                    append(value[index])
                    append(value[index + 1])
                }
            }
            index += 2
        } else {
            append(value[index])
            index += 1
        }
    }
}

/** Localized counterpart to Material 3 Text for app-owned, static labels. */
@Composable
fun LText(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    fontSize: TextUnit = TextUnit.Unspecified,
    fontStyle: FontStyle? = null,
    fontWeight: FontWeight? = null,
    fontFamily: FontFamily? = null,
    letterSpacing: TextUnit = TextUnit.Unspecified,
    textDecoration: TextDecoration? = null,
    textAlign: TextAlign? = null,
    lineHeight: TextUnit = TextUnit.Unspecified,
    overflow: TextOverflow = TextOverflow.Clip,
    softWrap: Boolean = true,
    maxLines: Int = Int.MAX_VALUE,
    minLines: Int = 1,
    onTextLayout: ((TextLayoutResult) -> Unit)? = null,
    style: TextStyle = androidx.compose.material3.LocalTextStyle.current,
) {
    val localization = LocalAppLocalization.current
    MaterialText(
        text = localization.text(text),
        modifier = modifier,
        color = color,
        fontSize = fontSize,
        fontStyle = fontStyle,
        fontWeight = fontWeight,
        fontFamily = fontFamily,
        letterSpacing = letterSpacing,
        textDecoration = textDecoration,
        textAlign = textAlign,
        lineHeight = lineHeight,
        overflow = overflow,
        softWrap = softWrap,
        maxLines = maxLines,
        minLines = minLines,
        onTextLayout = onTextLayout,
        style = style,
    )
}

/** The localized reason of an error; engine diagnostics are only behind the "Details" button. */
@Composable
fun LErrorText(
    text: String,
    modifier: Modifier = Modifier,
    color: Color = Color.Unspecified,
    style: TextStyle = androidx.compose.material3.LocalTextStyle.current,
) {
    val localization = LocalAppLocalization.current
    val details = localization.errorDetails(text)
    if (details == null) {
        MaterialText(localization.errorText(text), modifier, color = color, style = style)
    } else {
        Column(modifier) {
            MaterialText(localization.errorText(text), color = color, style = style)
            ErrorDetailsButton(details)
        }
    }
}
