package app.ledgera.operations

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.LocalizationCatalogs
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.ui.inFormScene
import java.io.File
import kotlin.test.Test
import kotlin.test.assertEquals

/** The journal says "Комиссия": the form of the same operation says so too and keeps the category of the engine. */
class OperationCategoryNameTest {
    @Test
    fun theCategoryOfTheEngineReadsInTheFormAsInTheJournal() {
        var category by mutableStateOf("Food")
        inFormScene({
            CompositionLocalProvider(LocalAppLocalization provides AppLocalization(AppLanguage.RUSSIAN, "KZ", catalogs())) {
                OperationCategoryField(category, listOf("Food", "Commission")) { category = it }
            }
        }) {
            type("Комиссия")
            assertEquals("Commission", category)
            type("Комиссия банка")
            assertEquals("Комиссия банка", category)
        }
    }

    private fun catalogs(): LocalizationCatalogs {
        val module = generateSequence(File("").absoluteFile) { it.parentFile }
            .map { if (File(it, "src/commonMain").isDirectory) it else File(it, "kotlin/ledgera-ui") }
            .first { File(it, "src/commonMain").isDirectory }
        val (en, ru, kk) = listOf("en", "ru", "kk").map {
            parseLocalizationCatalog(File(module, "src/commonMain/composeResources/files/i18n/$it.tsv").readBytes())
        }
        return buildLocalizationCatalogs(en, ru, kk)
    }
}
