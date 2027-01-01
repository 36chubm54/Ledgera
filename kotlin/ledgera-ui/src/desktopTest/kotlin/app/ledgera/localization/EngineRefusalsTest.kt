package app.ledgera.localization

import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue
import kotlin.test.fail

/**
 * The engine refuses in English, and the app translates the phrase. Every phrase of the engine is
 * therefore either in the catalogs or in `engine-internal-refusals.tsv`: the ones a person cannot
 * meet by using the program, or can do nothing about. Those are shown as an unknown failure with
 * "Details". A new phrase in neither place fails here.
 */
class EngineRefusalsTest {
    private val root: File = generateSequence(File("").absoluteFile) { it.parentFile }
        .first { File(it, "rust/ledgera_engine/storage/src").isDirectory }
    private val i18n = File(root, "kotlin/ledgera-ui/src/commonMain/composeResources/files/i18n")
    private val catalogs = buildLocalizationCatalogs(catalog("en"), catalog("ru"), catalog("kk"))
    private val internal: Set<Pair<String, String>> =
        File(root, "kotlin/ledgera-ui/src/desktopTest/resources/engine-internal-refusals.tsv").readLines()
            .filter { it.isNotBlank() && !it.startsWith("#") }
            .map { it.substringBefore('\t') to it.substringAfter('\t') }
            .toSet()
    private val refusals: Set<Pair<String, String>> = engineSources()
        .flatMap { file -> refusalsIn(file.readText()).map { file.name to it } }
        .toSet()

    @Test
    fun everyRefusalOfTheEngineIsTranslatedOrMarkedInternal() {
        assertTrue(refusals.size > 300, "only ${refusals.size} refusals found: the engine sources are read wrong")
        val missing = refusals.filterNot { (_, phrase) -> translated(phrase) } - internal
        if (missing.isNotEmpty()) {
            fail(
                "Refusals of the engine without a translation (add them to en/ru/kk.tsv, or to " +
                    "engine-internal-refusals.tsv if nobody can meet them in the program):\n" + missing.asLines(),
            )
        }
    }

    @Test
    fun theInternalListHasNothingExtra() {
        assertEquals("", (internal - refusals).asLines(), "the engine no longer has these phrases")
        assertEquals("", internal.filter { (_, phrase) -> translated(phrase) }.asLines(), "these are translated")
    }

    @Test
    fun theSourcesAreReadAsRustReadsThem() {
        val source = """
            const REFUSED: &str = "The ledger is refused";
            fn a<'a>(x: &'a str) -> Result<(), String> {
                // Err("in a comment")
                let quote = '"';
                sql("SELECT not a refusal");
                Err(format!("Wallet {} of \"{x}\" is \
                    not there", id(x)))
            }
            #[cfg(test)]
            mod tests { fn b() { Err("in a test") } }
        """.trimIndent()
        assertEquals(listOf("The ledger is refused", "Wallet {} of \"{x}\" is not there"), refusalsIn(source).sorted())
    }

    private fun Collection<Pair<String, String>>.asLines() =
        sortedWith(compareBy({ it.first }, { it.second })).joinToString("\n") { "${it.first}\t${it.second}" }

    private fun catalog(language: String) = parseLocalizationCatalog(File(i18n, "$language.tsv").readBytes())

    /** Only the first line of a refusal is for the person, see [AppLocalization.errorText]. */
    private fun translated(phrase: String): Boolean =
        catalogs.contains(PLACEHOLDER.replace(phrase.substringBefore("\\n")) { FIXED_VALUES[it.value] ?: "Xy1" })

    private fun engineSources(): List<File> =
        File(root, "rust/ledgera_engine/storage/src").walkTopDown()
            .filter { it.extension == "rs" && !it.name.endsWith("tests.rs") }.toList() +
            listOf("lib.rs", "dto.rs", "convert.rs").map { File(root, "rust/ledgera_engine/kotlin_ffi/src/$it") }

    /** Phrases (more than one word) given to `Err`, `ok_or`, `map_err` and the like, and named constants. */
    private fun refusalsIn(source: String): List<String> {
        val code = TESTS.split(source, limit = 2).first()
        val blank = StringBuilder(code)
        val literals = TOKEN.findAll(code).mapNotNull { token ->
            for (i in token.range) if (blank[i] != '\n') blank[i] = ' '
            val text = token.groups[1] ?: token.groups[2] ?: return@mapNotNull null
            token.range.first to LINE_BREAK.replace(text.value, "").replace("\\\"", "\"")
        }.toList()
        val refusing = REFUSING_CALL.findAll(blank).map { call ->
            var depth = 1
            var end = call.range.last + 1
            while (end < blank.length && depth > 0) {
                if (blank[end] == '(') depth++ else if (blank[end] == ')') depth--
                end++
            }
            call.range.last..end
        } + CONSTANT.findAll(blank).map { it.range }
        val ranges = refusing.toList()
        return literals
            .filter { (at, text) -> ' ' in text.trim() && ranges.any { at in it } }
            .map { it.second }
            .filterNot(SQL::containsMatchIn)
            .distinct()
    }

    private companion object {
        val TESTS = Regex("""\n#\[cfg\(test\)]\s*\n(?:#\[[^\n]*\n)*(?:pub(?:\(crate\))? )?mod \w+ \{""")
        val TOKEN = Regex(
            """//[^\n]*|/\*[\s\S]*?\*/|r#"([\s\S]*?)"#|"([^"\\]*+(?:\\[\s\S][^"\\]*+)*+)"|'(?:[^'\\]|\\.)'""",
        )
        val LINE_BREAK = Regex("""\\\n\s*""")
        val REFUSING_CALL =
            Regex("""\b(?:Err|ok_or|ok_or_else|map_err|validation_error|storage_error|errors\.push|with_cause)\s*\(""")
        val CONSTANT = Regex("""\bconst \w+: &(?:'static )?str =\s*[^;]*;""")
        val SQL = Regex("""\b(?:SELECT|INSERT|UPDATE|DELETE|CREATE|ALTER|PRAGMA|WHERE)\b|julianday\(|strftime\(""")
        val PLACEHOLDER = Regex("""\{[^{}]*}""")

        /** Placeholders that always hold one of a few words. */
        val FIXED_VALUES = mapOf("{row_label}" to "row 5", "{role}" to "source")
    }
}
