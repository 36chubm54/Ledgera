package app.ledgera.localization

/** Region-dependent formats shared by Compose input validation and Desktop display formatting. */
object RegionFormatRuntime {
    // Written on the UI thread, read by ViewModel coroutines on other dispatchers.
    @kotlin.concurrent.Volatile
    var regionCode: String = "KZ"

    fun datePattern(region: String = regionCode): String = when (region.uppercase()) {
        in MONTH_FIRST_REGIONS -> "MM/dd/yyyy"
        in YEAR_FIRST_REGIONS -> "yyyy-MM-dd"
        in SLASH_DAY_FIRST_REGIONS -> "dd/MM/yyyy"
        else -> "dd.MM.yyyy"
    }

    fun decimalSeparator(region: String = regionCode): Char =
        if (region.uppercase() in COMMA_DECIMAL_REGIONS) ',' else '.'

    /**
     * Formats [value] with exactly [fractionDigits] digits and the region's decimal separator.
     * Independent of the JVM default locale, so the selected region is the only source of truth.
     */
    fun formatDecimal(value: Double, fractionDigits: Int = 2, region: String = regionCode): String {
        if (!value.isFinite()) return value.toString()
        var factor = 1L
        repeat(fractionDigits) { factor *= 10L }
        // Half-up, like %.Nf; kotlin.math.round would round half to even.
        val scaled = kotlin.math.floor(kotlin.math.abs(value) * factor + 0.5).toLong()
        val sign = if (value < 0 && scaled != 0L) "-" else ""
        val whole = scaled / factor
        if (fractionDigits == 0) return "$sign$whole"
        val fraction = (scaled % factor).toString().padStart(fractionDigits, '0')
        return "$sign$whole${decimalSeparator(region)}$fraction"
    }

    /** Re-renders a canonical engine number such as `1234.50` with the region's decimal separator. */
    fun localizeNumber(value: String, region: String = regionCode): String {
        val trimmed = value.trim()
        if (!CANONICAL_NUMBER.matches(trimmed)) return value
        return trimmed.replace('.', decimalSeparator(region))
    }

    private val CANONICAL_NUMBER = Regex("[-+]?\\d+(\\.\\d+)?")
    private val MONTH_FIRST_REGIONS = setOf("US", "PH")
    private val YEAR_FIRST_REGIONS = setOf("CN", "JP", "KR", "TW")
    private val SLASH_DAY_FIRST_REGIONS = setOf("AU", "GB", "IE", "IN", "NZ", "ZA")
    private val COMMA_DECIMAL_REGIONS = setOf(
        "AD", "AL", "AR", "AT", "BA", "BE", "BG", "BR", "BY", "CH", "CL", "CO", "CR",
        "CY", "CZ", "DE", "DK", "EE", "ES", "FI", "FR", "GR", "HR", "HU", "ID", "IS",
        "IT", "KZ", "LT", "LU", "LV", "MD", "ME", "MK", "NL", "NO", "PE", "PL", "PT",
        "RO", "RS", "RU", "SE", "SI", "SK", "TR", "UA", "UY", "VE",
    )
}

/** `%.Nf` replacement that follows the selected region instead of the JVM default locale. */
fun Double.regionDecimal(fractionDigits: Int = 2): String =
    RegionFormatRuntime.formatDecimal(this, fractionDigits)

/** Engine decimal string rendered with the selected region's decimal separator. */
fun String.regionNumber(): String = RegionFormatRuntime.localizeNumber(this)
