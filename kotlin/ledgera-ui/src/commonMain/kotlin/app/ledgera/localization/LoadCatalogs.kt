package app.ledgera.localization

import app.ledgera.resources.Res

/** Reads the texts of the app. One malformed row leaves every text in English: [onFailure] makes that visible. */
suspend fun loadLocalizationCatalogs(onFailure: (Throwable) -> Unit): LocalizationCatalogs = runCatching {
    buildLocalizationCatalogs(
        english = parseLocalizationCatalog(Res.readBytes("files/i18n/en.tsv")),
        russian = parseLocalizationCatalog(Res.readBytes("files/i18n/ru.tsv")),
        kazakh = parseLocalizationCatalog(Res.readBytes("files/i18n/kk.tsv")),
    ).also { it.warmUp() }
}.getOrElse {
    onFailure(it)
    LocalizationCatalogs.Empty
}
