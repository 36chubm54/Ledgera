package app.ledgera.runtime

import app.ledgera.localization.HomeRegion
import com.sun.jna.Function
import java.util.TimeZone

/** The country of this computer: the one set in the system, or else the one of its time zone. */
internal class DesktopHomeRegion(
    private val system: String = System.getProperty("os.name").orEmpty(),
    private val environment: (String) -> String? = System::getenv,
    private val timeZone: () -> String = { TimeZone.getDefault().id },
    private val windowsCountry: () -> String? = ::windowsCountry,
) {
    fun find(): String? = HomeRegion.of(listOf(if (system.startsWith("Windows")) set() else formats()), timeZone())

    /** "Country or region" in the settings of Windows. */
    private fun set(): String? = runCatching(windowsCountry).getOrNull()

    /** "kk_KZ.UTF-8": Linux keeps the format of money apart from the language. */
    private fun formats(): String? = environment("LC_MONETARY")?.substringAfter('_', "")?.takeWhile(Char::isLetter)
}

private fun windowsCountry(): String? {
    val name = CharArray(GEO_NAME_LENGTH)
    val length = Function.getFunction("kernel32", "GetUserDefaultGeoName").invokeInt(arrayOf<Any>(name, name.size))
    return if (length > 1) name.concatToString(0, length - 1) else null
}

private const val GEO_NAME_LENGTH = 16
