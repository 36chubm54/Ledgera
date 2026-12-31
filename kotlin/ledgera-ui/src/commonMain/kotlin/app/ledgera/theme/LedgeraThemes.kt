package app.ledgera.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp

/**
 * Registry of Ledgera color themes.
 *
 * A theme is a pair of palettes, one for the light mode and one for the dark mode; the mode itself
 * (System / Light / Dark) is chosen separately in [AppearanceSettings]. Every palette lists the full
 * Material 3 scheme plus [LedgeraColors] as explicit color codes, so a theme reads as one table.
 * Values that every theme shares (error colors, income/expense/warning) come from the defaults of
 * [lightPalette] / [darkPalette] and can be overridden per theme.
 *
 * To add a theme: declare it below with a new stable [LedgeraColorTheme.id], add it to [all], and add
 * its [LedgeraColorTheme.label] to every i18n catalog. Ids are persisted, so never rename one.
 */
object LedgeraThemes {

    /** The original warm palette with a teal accent. */
    val Ledgera = LedgeraColorTheme(
        id = "ledgera",
        label = "Ledgera",
        light = lightPalette(
            primary = 0xFF285C52,
            primaryContainer = 0xFFD3ECE5,
            onPrimaryContainer = 0xFF002019,
            secondary = 0xFF4F6360,
            secondaryContainer = 0xFFD5E6E1,
            onSecondaryContainer = 0xFF0C1F1C,
            tertiary = 0xFF9C6A2F,
            tertiaryContainer = 0xFFFFDDB5,
            onTertiaryContainer = 0xFF321A00,
            background = 0xFFF2EEE7,
            onSurface = 0xFF1D1B19,
            surface = 0xFFFFFBF4,
            surfaceVariant = 0xFFE9E3D8,
            onSurfaceVariant = 0xFF4B4841,
            surfaceDim = 0xFFE8E2D8,
            surfaceContainerLow = 0xFFFBF7F0,
            surfaceContainerHigh = 0xFFFFFCF7,
            outline = 0xFF7B776F,
            outlineVariant = 0xFFD5CFC4,
            inverseSurface = 0xFF32302D,
            inverseOnSurface = 0xFFF5F0E8,
            muted = 0xFF6A675F,
        ),
        dark = darkPalette(
            primary = 0xFF8DD8C8,
            onPrimary = 0xFF00382F,
            primaryContainer = 0xFF2D4A44,
            onPrimaryContainer = 0xFFCDEEE6,
            secondary = 0xFFB4CCC6,
            onSecondary = 0xFF1F3531,
            secondaryContainer = 0xFF354B47,
            onSecondaryContainer = 0xFFD0E8E2,
            tertiary = 0xFFE8B776,
            onTertiary = 0xFF4F2B00,
            tertiaryContainer = 0xFF704A15,
            onTertiaryContainer = 0xFFFFDDB5,
            background = 0xFF171A18,
            onSurface = 0xFFE6E2DB,
            surface = 0xFF1C211E,
            surfaceVariant = 0xFF39403C,
            onSurfaceVariant = 0xFFC3CAC4,
            surfaceBright = 0xFF353B37,
            surfaceDim = 0xFF151816,
            surfaceContainerLowest = 0xFF121513,
            surfaceContainerLow = 0xFF1A1F1C,
            surfaceContainer = 0xFF1F2421,
            surfaceContainerHigh = 0xFF232925,
            surfaceContainerHighest = 0xFF262C28,
            outline = 0xFF8B938D,
            outlineVariant = 0xFF414844,
            inverseOnSurface = 0xFF30312D,
            muted = 0xFFA9B0AA,
        ),
    )

    /** Cool blue accent on blue-gray surfaces. */
    val Ocean = LedgeraColorTheme(
        id = "ocean",
        label = "Ocean",
        light = lightPalette(
            primary = 0xFF1F5A8A,
            primaryContainer = 0xFFD2E4F7,
            onPrimaryContainer = 0xFF001D33,
            secondary = 0xFF4E6072,
            secondaryContainer = 0xFFD6E3F0,
            onSecondaryContainer = 0xFF0B1D2B,
            tertiary = 0xFF2E6B73,
            tertiaryContainer = 0xFFC6ECF0,
            onTertiaryContainer = 0xFF001F23,
            background = 0xFFEAEFF5,
            onSurface = 0xFF191C20,
            surface = 0xFFF9FBFE,
            surfaceVariant = 0xFFDEE5EE,
            onSurfaceVariant = 0xFF42484F,
            surfaceDim = 0xFFD9DFE7,
            surfaceContainerLow = 0xFFF4F7FB,
            surfaceContainerHigh = 0xFFFBFCFE,
            outline = 0xFF72787F,
            outlineVariant = 0xFFC6CDD6,
            inverseSurface = 0xFF2E3135,
            inverseOnSurface = 0xFFEFF1F5,
            muted = 0xFF595F69,
        ),
        dark = darkPalette(
            primary = 0xFF9ECAF5,
            onPrimary = 0xFF003355,
            primaryContainer = 0xFF1F3D5A,
            onPrimaryContainer = 0xFFD2E4F7,
            secondary = 0xFFB6C8DA,
            onSecondary = 0xFF203241,
            secondaryContainer = 0xFF364858,
            onSecondaryContainer = 0xFFD6E3F0,
            tertiary = 0xFF8FD3DC,
            onTertiary = 0xFF00363C,
            tertiaryContainer = 0xFF1E4D54,
            onTertiaryContainer = 0xFFC6ECF0,
            background = 0xFF13171C,
            onSurface = 0xFFE2E6EB,
            surface = 0xFF181D23,
            surfaceVariant = 0xFF37404A,
            onSurfaceVariant = 0xFFC1C8D1,
            surfaceBright = 0xFF333A43,
            surfaceDim = 0xFF12161A,
            surfaceContainerLowest = 0xFF0F1317,
            surfaceContainerLow = 0xFF161B21,
            surfaceContainer = 0xFF1B2027,
            surfaceContainerHigh = 0xFF20262D,
            surfaceContainerHighest = 0xFF242A32,
            outline = 0xFF8A929B,
            outlineVariant = 0xFF3F4851,
            inverseOnSurface = 0xFF2D3136,
            muted = 0xFFA6AEB8,
        ),
    )

    /** Neutral grays with a slate accent. */
    val Graphite = LedgeraColorTheme(
        id = "graphite",
        label = "Graphite",
        light = lightPalette(
            primary = 0xFF3D4650,
            primaryContainer = 0xFFDDE1E6,
            onPrimaryContainer = 0xFF141A20,
            secondary = 0xFF5A5F66,
            secondaryContainer = 0xFFE0E2E6,
            onSecondaryContainer = 0xFF171B20,
            tertiary = 0xFF6A5F52,
            tertiaryContainer = 0xFFEDE1D3,
            onTertiaryContainer = 0xFF241A0F,
            background = 0xFFEEEFF1,
            onSurface = 0xFF1B1C1E,
            surface = 0xFFFAFAFB,
            surfaceVariant = 0xFFE1E2E5,
            onSurfaceVariant = 0xFF45474B,
            surfaceDim = 0xFFDCDDDF,
            surfaceContainerLow = 0xFFF6F6F7,
            surfaceContainerHigh = 0xFFFCFCFD,
            outline = 0xFF75777B,
            outlineVariant = 0xFFC8CACE,
            inverseSurface = 0xFF2F3033,
            inverseOnSurface = 0xFFF1F1F3,
            muted = 0xFF5E6064,
        ),
        dark = darkPalette(
            primary = 0xFFC2C8D0,
            onPrimary = 0xFF2A3139,
            primaryContainer = 0xFF3A4149,
            onPrimaryContainer = 0xFFDDE1E6,
            secondary = 0xFFC3C6CC,
            onSecondary = 0xFF2C3036,
            secondaryContainer = 0xFF41454B,
            onSecondaryContainer = 0xFFE0E2E6,
            tertiary = 0xFFD6C6B3,
            onTertiary = 0xFF3A2F22,
            tertiaryContainer = 0xFF524638,
            onTertiaryContainer = 0xFFEDE1D3,
            background = 0xFF141516,
            onSurface = 0xFFE3E3E5,
            surface = 0xFF1A1B1D,
            surfaceVariant = 0xFF3B3D41,
            onSurfaceVariant = 0xFFC5C6CA,
            surfaceBright = 0xFF36383B,
            surfaceDim = 0xFF121314,
            surfaceContainerLowest = 0xFF0F1011,
            surfaceContainerLow = 0xFF18191B,
            surfaceContainer = 0xFF1D1E20,
            surfaceContainerHigh = 0xFF222325,
            surfaceContainerHighest = 0xFF26272A,
            outline = 0xFF8E9095,
            outlineVariant = 0xFF44464A,
            inverseOnSurface = 0xFF2F3033,
            muted = 0xFFA8AAAE,
        ),
    )

    /** Soft violet accent with a rose tertiary. */
    val Lavender = LedgeraColorTheme(
        id = "lavender",
        label = "Lavender",
        light = lightPalette(
            primary = 0xFF5E4B8B,
            primaryContainer = 0xFFE8DEFF,
            onPrimaryContainer = 0xFF1B0B45,
            secondary = 0xFF625B71,
            secondaryContainer = 0xFFE8DEF8,
            onSecondaryContainer = 0xFF1E192B,
            tertiary = 0xFF7D5260,
            tertiaryContainer = 0xFFFFD8E4,
            onTertiaryContainer = 0xFF31101D,
            background = 0xFFF1EDF5,
            onSurface = 0xFF1D1B20,
            surface = 0xFFFCFAFE,
            surfaceVariant = 0xFFE7E0EC,
            onSurfaceVariant = 0xFF49454F,
            surfaceDim = 0xFFDFDAE4,
            surfaceContainerLow = 0xFFF9F6FC,
            surfaceContainerHigh = 0xFFFDFCFF,
            outline = 0xFF7A757F,
            outlineVariant = 0xFFCBC4D2,
            inverseSurface = 0xFF322F35,
            inverseOnSurface = 0xFFF5EFF7,
            muted = 0xFF67626E,
        ),
        dark = darkPalette(
            primary = 0xFFCFBDFE,
            onPrimary = 0xFF32215C,
            primaryContainer = 0xFF463873,
            onPrimaryContainer = 0xFFE8DEFF,
            secondary = 0xFFCCC2DC,
            onSecondary = 0xFF332D41,
            secondaryContainer = 0xFF4A4458,
            onSecondaryContainer = 0xFFE8DEF8,
            tertiary = 0xFFEFB8C8,
            onTertiary = 0xFF492532,
            tertiaryContainer = 0xFF633B48,
            onTertiaryContainer = 0xFFFFD8E4,
            background = 0xFF17151B,
            onSurface = 0xFFE7E1E9,
            surface = 0xFF1D1A22,
            surfaceVariant = 0xFF3E3A45,
            onSurfaceVariant = 0xFFCAC4D0,
            surfaceBright = 0xFF3A3640,
            surfaceDim = 0xFF141217,
            surfaceContainerLowest = 0xFF110F14,
            surfaceContainerLow = 0xFF1A181E,
            surfaceContainer = 0xFF1F1C24,
            surfaceContainerHigh = 0xFF24212A,
            surfaceContainerHighest = 0xFF28252E,
            outline = 0xFF938F99,
            outlineVariant = 0xFF49454F,
            inverseOnSurface = 0xFF322F35,
            muted = 0xFFADA7B5,
        ),
    )

    /** Warm orange accent with an olive tertiary. */
    val Amber = LedgeraColorTheme(
        id = "amber",
        label = "Amber",
        light = lightPalette(
            primary = 0xFF8B4A12,
            primaryContainer = 0xFFFFDCC2,
            onPrimaryContainer = 0xFF2E1500,
            secondary = 0xFF735A47,
            secondaryContainer = 0xFFFBDDC9,
            onSecondaryContainer = 0xFF2B1709,
            tertiary = 0xFF5D6230,
            tertiaryContainer = 0xFFE2E8AA,
            onTertiaryContainer = 0xFF1A1E00,
            background = 0xFFF7EDE3,
            onSurface = 0xFF221A14,
            surface = 0xFFFFFAF5,
            surfaceVariant = 0xFFF0E0D2,
            onSurfaceVariant = 0xFF52443A,
            surfaceDim = 0xFFEADDD1,
            surfaceContainerLow = 0xFFFDF6EF,
            surfaceContainerHigh = 0xFFFFFCF8,
            outline = 0xFF85746A,
            outlineVariant = 0xFFD7C3B5,
            inverseSurface = 0xFF382E28,
            inverseOnSurface = 0xFFFDEEE3,
            muted = 0xFF6E6157,
            // Olive-yellow warnings so they do not blend with the orange accent.
            warning = 0xFF6B6200,
            warningContainer = 0xFFF0E58A,
            onWarningContainer = 0xFF1F1C00,
        ),
        dark = darkPalette(
            primary = 0xFFFFB77C,
            onPrimary = 0xFF4C2700,
            primaryContainer = 0xFF6B3A0C,
            onPrimaryContainer = 0xFFFFDCC2,
            secondary = 0xFFE3C0A8,
            onSecondary = 0xFF412C1C,
            secondaryContainer = 0xFF5A4231,
            onSecondaryContainer = 0xFFFBDDC9,
            tertiary = 0xFFC6CC90,
            onTertiary = 0xFF2F3305,
            tertiaryContainer = 0xFF454A1A,
            onTertiaryContainer = 0xFFE2E8AA,
            background = 0xFF1A1612,
            onSurface = 0xFFEDE0D6,
            surface = 0xFF201B17,
            surfaceVariant = 0xFF463C34,
            onSurfaceVariant = 0xFFD7C3B5,
            surfaceBright = 0xFF3E3631,
            surfaceDim = 0xFF16120F,
            surfaceContainerLowest = 0xFF120F0C,
            surfaceContainerLow = 0xFF1E1915,
            surfaceContainer = 0xFF231E19,
            surfaceContainerHigh = 0xFF28221D,
            surfaceContainerHighest = 0xFF2C2621,
            outline = 0xFF9F8D81,
            outlineVariant = 0xFF52443A,
            inverseOnSurface = 0xFF382E28,
            muted = 0xFFB5A69B,
            warning = 0xFFD8C95A,
            warningContainer = 0xFF4D4600,
            onWarningContainer = 0xFFF0E58A,
        ),
    )

    /** Every theme offered in Settings, in display order. */
    val all: List<LedgeraColorTheme> = listOf(Ledgera, Ocean, Graphite, Lavender, Amber)

    /** The theme used on first launch and whenever a saved id is unknown. */
    val default: LedgeraColorTheme get() = Ledgera

    /** Looks a theme up by its persisted id; unknown or missing ids fall back to [default]. */
    fun byId(id: String?): LedgeraColorTheme {
        val key = id?.trim().orEmpty()
        return all.firstOrNull { it.id.equals(key, ignoreCase = true) } ?: default
    }
}

/** One color theme: a light and a dark palette under a stable id. */
@Immutable
data class LedgeraColorTheme(
    /** Persisted identifier; must stay stable across releases. */
    val id: String,
    /** English source label, translated through the i18n catalogs. */
    val label: String,
    val light: ThemePalette,
    val dark: ThemePalette,
)

/** Everything a screen needs to draw one mode of a theme. */
@Immutable
data class ThemePalette(
    val material: ColorScheme,
    val ledgera: LedgeraColors,
)

/** Picks the palette for the resolved mode, applying [withTrueBlack] to dark palettes if asked. */
fun LedgeraColorTheme.palette(dark: Boolean, trueBlack: Boolean = false): ThemePalette = when {
    !dark -> light
    trueBlack -> this.dark.withTrueBlack()
    else -> this.dark
}

/**
 * True-black variant of a dark palette for OLED screens: background and pages are pure black so
 * unlit pixels stay off, while cards and containers keep a faint tint of the theme so they remain
 * distinguishable (cards are also outlined).
 */
fun ThemePalette.withTrueBlack(): ThemePalette {
    val scheme = material
    fun dim(color: Color, keep: Float) = lerp(Color.Black, color, keep)
    return copy(
        material = scheme.copy(
            background = Color.Black,
            surface = Color.Black,
            surfaceDim = Color.Black,
            surfaceContainerLowest = Color.Black,
            surfaceContainerLow = dim(scheme.surfaceContainerLow, 0.5f),
            surfaceContainer = dim(scheme.surfaceContainer, 0.65f),
            surfaceContainerHigh = dim(scheme.surfaceContainerHigh, 0.75f),
            surfaceContainerHighest = dim(scheme.surfaceContainerHighest, 0.9f),
            surfaceBright = dim(scheme.surfaceBright, 0.75f),
            surfaceVariant = dim(scheme.surfaceVariant, 0.75f),
            inverseOnSurface = Color.Black,
        ),
        ledgera = ledgera.copy(page = Color.Black, row = Color.Black, rowMarked = darkMarkedRow(scheme.primaryContainer, Color.Black)),
    )
}

// Shared defaults. A theme overrides any of them by passing its own value.
private const val LIGHT_ERROR = 0xFFB3261E
private const val LIGHT_ERROR_CONTAINER = 0xFFFFDAD6
private const val LIGHT_ON_ERROR_CONTAINER = 0xFF410002
private const val LIGHT_INCOME = 0xFF297046
private const val LIGHT_EXPENSE = 0xFFB3261E
private const val LIGHT_WARNING = 0xFF88581E
private const val LIGHT_WARNING_CONTAINER = 0xFFFFDDB5
private const val LIGHT_ON_WARNING_CONTAINER = 0xFF321A00

private const val DARK_ERROR = 0xFFFFB4AB
private const val DARK_ON_ERROR = 0xFF690005
private const val DARK_ERROR_CONTAINER = 0xFF4A2522
private const val DARK_ON_ERROR_CONTAINER = 0xFFFFDAD6
private const val DARK_INCOME = 0xFF8FD6A8
private const val DARK_EXPENSE = 0xFFFFB4AB
private const val DARK_WARNING = 0xFFE8B776
private const val DARK_WARNING_CONTAINER = 0xFF704A15
private const val DARK_ON_WARNING_CONTAINER = 0xFFFFDDB5

private const val WHITE = 0xFFFFFFFF

private fun c(argb: Long) = Color(argb)

private fun lightPalette(
    primary: Long,
    onPrimary: Long = WHITE,
    primaryContainer: Long,
    onPrimaryContainer: Long,
    secondary: Long,
    onSecondary: Long = WHITE,
    secondaryContainer: Long,
    onSecondaryContainer: Long,
    tertiary: Long,
    onTertiary: Long = WHITE,
    tertiaryContainer: Long,
    onTertiaryContainer: Long,
    background: Long,
    onSurface: Long,
    surface: Long,
    surfaceVariant: Long,
    onSurfaceVariant: Long,
    surfaceDim: Long,
    surfaceBright: Long = surface,
    surfaceContainerLowest: Long = WHITE,
    surfaceContainerLow: Long,
    surfaceContainer: Long = surface,
    surfaceContainerHigh: Long,
    surfaceContainerHighest: Long = WHITE,
    outline: Long,
    outlineVariant: Long,
    inverseSurface: Long,
    inverseOnSurface: Long,
    inversePrimary: Long = primaryContainer,
    error: Long = LIGHT_ERROR,
    onError: Long = WHITE,
    errorContainer: Long = LIGHT_ERROR_CONTAINER,
    onErrorContainer: Long = LIGHT_ON_ERROR_CONTAINER,
    muted: Long,
    income: Long = LIGHT_INCOME,
    expense: Long = LIGHT_EXPENSE,
    success: Long = income,
    warning: Long = LIGHT_WARNING,
    warningContainer: Long = LIGHT_WARNING_CONTAINER,
    onWarningContainer: Long = LIGHT_ON_WARNING_CONTAINER,
) = ThemePalette(
    material = lightColorScheme(
        primary = c(primary),
        onPrimary = c(onPrimary),
        primaryContainer = c(primaryContainer),
        onPrimaryContainer = c(onPrimaryContainer),
        inversePrimary = c(inversePrimary),
        secondary = c(secondary),
        onSecondary = c(onSecondary),
        secondaryContainer = c(secondaryContainer),
        onSecondaryContainer = c(onSecondaryContainer),
        tertiary = c(tertiary),
        onTertiary = c(onTertiary),
        tertiaryContainer = c(tertiaryContainer),
        onTertiaryContainer = c(onTertiaryContainer),
        background = c(background),
        onBackground = c(onSurface),
        surface = c(surface),
        onSurface = c(onSurface),
        surfaceVariant = c(surfaceVariant),
        onSurfaceVariant = c(onSurfaceVariant),
        surfaceTint = c(primary),
        inverseSurface = c(inverseSurface),
        inverseOnSurface = c(inverseOnSurface),
        error = c(error),
        onError = c(onError),
        errorContainer = c(errorContainer),
        onErrorContainer = c(onErrorContainer),
        outline = c(outline),
        outlineVariant = c(outlineVariant),
        surfaceBright = c(surfaceBright),
        surfaceDim = c(surfaceDim),
        surfaceContainerLowest = c(surfaceContainerLowest),
        surfaceContainerLow = c(surfaceContainerLow),
        surfaceContainer = c(surfaceContainer),
        surfaceContainerHigh = c(surfaceContainerHigh),
        surfaceContainerHighest = c(surfaceContainerHighest),
    ),
    ledgera = LedgeraColors(
        income = c(income),
        expense = c(expense),
        warning = c(warning),
        warningContainer = c(warningContainer),
        onWarningContainer = c(onWarningContainer),
        success = c(success),
        muted = c(muted),
        page = c(background),
        row = lerp(c(surface), c(surfaceVariant), 0.33f),
        rowMarked = c(primaryContainer),
    ),
)

private fun darkPalette(
    primary: Long,
    onPrimary: Long,
    primaryContainer: Long,
    onPrimaryContainer: Long,
    secondary: Long,
    onSecondary: Long,
    secondaryContainer: Long,
    onSecondaryContainer: Long,
    tertiary: Long,
    onTertiary: Long,
    tertiaryContainer: Long,
    onTertiaryContainer: Long,
    background: Long,
    onSurface: Long,
    surface: Long,
    surfaceVariant: Long,
    onSurfaceVariant: Long,
    surfaceBright: Long,
    surfaceDim: Long,
    surfaceContainerLowest: Long,
    surfaceContainerLow: Long,
    surfaceContainer: Long,
    surfaceContainerHigh: Long,
    surfaceContainerHighest: Long,
    outline: Long,
    outlineVariant: Long,
    inverseSurface: Long = onSurface,
    inverseOnSurface: Long,
    inversePrimary: Long = primaryContainer,
    error: Long = DARK_ERROR,
    onError: Long = DARK_ON_ERROR,
    errorContainer: Long = DARK_ERROR_CONTAINER,
    onErrorContainer: Long = DARK_ON_ERROR_CONTAINER,
    muted: Long,
    income: Long = DARK_INCOME,
    expense: Long = DARK_EXPENSE,
    success: Long = income,
    warning: Long = DARK_WARNING,
    warningContainer: Long = DARK_WARNING_CONTAINER,
    onWarningContainer: Long = DARK_ON_WARNING_CONTAINER,
) = ThemePalette(
    material = darkColorScheme(
        primary = c(primary),
        onPrimary = c(onPrimary),
        primaryContainer = c(primaryContainer),
        onPrimaryContainer = c(onPrimaryContainer),
        inversePrimary = c(inversePrimary),
        secondary = c(secondary),
        onSecondary = c(onSecondary),
        secondaryContainer = c(secondaryContainer),
        onSecondaryContainer = c(onSecondaryContainer),
        tertiary = c(tertiary),
        onTertiary = c(onTertiary),
        tertiaryContainer = c(tertiaryContainer),
        onTertiaryContainer = c(onTertiaryContainer),
        background = c(background),
        onBackground = c(onSurface),
        surface = c(surface),
        onSurface = c(onSurface),
        surfaceVariant = c(surfaceVariant),
        onSurfaceVariant = c(onSurfaceVariant),
        surfaceTint = c(primary),
        inverseSurface = c(inverseSurface),
        inverseOnSurface = c(inverseOnSurface),
        error = c(error),
        onError = c(onError),
        errorContainer = c(errorContainer),
        onErrorContainer = c(onErrorContainer),
        outline = c(outline),
        outlineVariant = c(outlineVariant),
        surfaceBright = c(surfaceBright),
        surfaceDim = c(surfaceDim),
        surfaceContainerLowest = c(surfaceContainerLowest),
        surfaceContainerLow = c(surfaceContainerLow),
        surfaceContainer = c(surfaceContainer),
        surfaceContainerHigh = c(surfaceContainerHigh),
        surfaceContainerHighest = c(surfaceContainerHighest),
    ),
    ledgera = LedgeraColors(
        income = c(income),
        expense = c(expense),
        warning = c(warning),
        warningContainer = c(warningContainer),
        onWarningContainer = c(onWarningContainer),
        success = c(success),
        muted = c(muted),
        page = c(surface),
        row = c(surfaceContainerLowest),
        rowMarked = darkMarkedRow(c(primaryContainer), c(surfaceContainerLowest)),
    ),
)

/** The accent itself is too bright for the muted text of a row. */
private fun darkMarkedRow(accent: Color, row: Color) = lerp(accent, row, 0.2f)
