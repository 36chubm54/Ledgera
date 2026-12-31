package app.ledgera.theme

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.animation.core.Easing
import androidx.compose.animation.core.FiniteAnimationSpec
import androidx.compose.animation.core.tween
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

/**
 * True on a phone: a tighter page, its own type scale and one column. A narrow desktop window is not
 * a phone, it is still read from a desk and driven by a mouse.
 */
val LocalPhoneLayout = staticCompositionLocalOf { false }

/**
 * Whether a window of [width] by [height] dp is that of a phone. One on its side is wide enough for the
 * layout of a tablet, but too low for its bars and side-by-side cards.
 */
fun isPhoneWindow(width: Int, height: Int): Boolean = width < PHONE_MAX_WIDTH_DP || height < PHONE_MAX_HEIGHT_DP

private const val PHONE_MAX_WIDTH_DP = 600
private const val PHONE_MAX_HEIGHT_DP = 480

/** True where a form takes the whole screen: a phone, also on its side, where a dialog has no room over the keyboard. */
val LocalFullScreenForms = staticCompositionLocalOf { false }

/**
 * Spacing scale shared by every screen. Layout code should use these values instead of
 * ad-hoc dp literals so that pages, cards, forms and dialogs keep the same rhythm.
 */
object LedgeraSpacing {
    val xxs = 2.dp
    val xs = 4.dp
    val sm = 8.dp
    val md = 12.dp
    val lg = 16.dp
    val xl = 24.dp
    val xxl = 32.dp

    /** Outer padding of a section page. */
    val page: Dp
        @Composable @ReadOnlyComposable
        get() = if (LocalPhoneLayout.current) lg else xl

    /** Gap between top-level blocks (cards) on a page. */
    val section: Dp
        @Composable @ReadOnlyComposable
        get() = if (LocalPhoneLayout.current) md else lg

    /** Inner padding of a card. */
    val card: Dp
        @Composable @ReadOnlyComposable
        get() = if (LocalPhoneLayout.current) md else lg

    /** Over and under the bar of a phone and at the top of its page, so the blocks stand [section] apart. */
    val phoneBar = 6.dp

    /** Gap between fields in a form or rows inside a card. */
    val field = sm

    /** Gap between buttons in an action row. */
    val action = sm
}

/**
 * Motion: one easing curve and two durations for the whole app. Feedback (hover, selection, toggles)
 * is short; things that enter or change shape (chart bars, donut segments, toasts) take a little longer.
 */
object LedgeraMotion {
    val easing: Easing = CubicBezierEasing(0.22f, 1f, 0.36f, 1f)
    const val FEEDBACK_MILLIS = 160
    const val ENTER_MILLIS = 320

    /** From one screen or tab to another. */
    const val PLACE_MILLIS = 200

    fun <T> feedback(): FiniteAnimationSpec<T> = tween(FEEDBACK_MILLIS, easing = easing)

    fun <T> enter(): FiniteAnimationSpec<T> = tween(ENTER_MILLIS, easing = easing)
}

/** Fixed widths used by dialogs. */
object LedgeraDialogWidth {
    val confirm = 360.dp
    val form = 420.dp
    val wide = 560.dp
}

internal val LedgeraShapes = Shapes(
    extraSmall = RoundedCornerShape(4.dp),
    small = RoundedCornerShape(6.dp),
    medium = RoundedCornerShape(10.dp),
    large = RoundedCornerShape(16.dp),
    extraLarge = RoundedCornerShape(20.dp),
)

/**
 * Typography roles:
 * - headlineMedium: the one key figure of a page (net worth on the dashboard);
 * - titleLarge: metric values on summary cards;
 * - titleMedium: section (card) titles;
 * - titleSmall: list row titles;
 * - bodyMedium: regular text;
 * - bodySmall: captions and hints (use [LedgeraColors.muted]);
 * - labelLarge: buttons.
 *
 * Hierarchy comes from size and color; weights stay at 400 and 500. Every role uses tabular
 * figures, so amounts line up digit by digit in columns, like a ledger page.
 */
internal val LedgeraTypography: Typography = Typography().let { base ->
    base.copy(
        headlineMedium = base.headlineMedium.copy(fontSize = 28.sp, lineHeight = 36.sp, fontWeight = FontWeight.Medium),
        headlineSmall = base.headlineSmall.copy(fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.Medium),
        titleLarge = base.titleLarge.copy(fontSize = 20.sp, lineHeight = 28.sp, fontWeight = FontWeight.Medium),
        titleMedium = base.titleMedium.copy(fontSize = 16.sp, lineHeight = 24.sp, fontWeight = FontWeight.Medium),
        titleSmall = base.titleSmall.copy(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium),
        bodyLarge = base.bodyLarge.copy(fontSize = 15.sp, lineHeight = 22.sp),
        bodyMedium = base.bodyMedium.copy(fontSize = 14.sp, lineHeight = 20.sp),
        bodySmall = base.bodySmall.copy(fontSize = 12.sp, lineHeight = 16.sp),
        labelLarge = base.labelLarge.copy(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium),
    ).withTabularFigures()
}

/**
 * The same roles on a phone. Amounts, row titles and captions are read at arm's length, so they grow a
 * step; headings shrink, since a line holds about 40 characters. No extra tracking: it only widens text.
 */
internal val LedgeraPhoneTypography: Typography = LedgeraTypography.let { base ->
    base.copy(
        headlineMedium = base.headlineMedium.copy(fontSize = 26.sp, lineHeight = 32.sp),
        headlineSmall = base.headlineSmall.copy(fontSize = 20.sp, lineHeight = 26.sp),
        titleLarge = base.titleLarge.copy(fontSize = 18.sp, lineHeight = 24.sp),
        titleMedium = base.titleMedium.copy(lineHeight = 22.sp, letterSpacing = 0.sp),
        titleSmall = base.titleSmall.copy(fontSize = 15.sp, letterSpacing = 0.sp),
        bodyLarge = base.bodyLarge.copy(fontSize = 16.sp, letterSpacing = 0.sp),
        bodyMedium = base.bodyMedium.copy(letterSpacing = 0.sp),
        bodySmall = base.bodySmall.copy(fontSize = 13.sp, lineHeight = 18.sp, letterSpacing = 0.sp),
        labelLarge = base.labelLarge.copy(letterSpacing = 0.sp),
        labelMedium = base.labelMedium.copy(letterSpacing = 0.sp),
        labelSmall = base.labelSmall.copy(letterSpacing = 0.sp),
    )
}

private const val TabularFigures = "tnum"

private fun Typography.withTabularFigures(): Typography = copy(
    displayLarge = displayLarge.copy(fontFeatureSettings = TabularFigures),
    displayMedium = displayMedium.copy(fontFeatureSettings = TabularFigures),
    displaySmall = displaySmall.copy(fontFeatureSettings = TabularFigures),
    headlineLarge = headlineLarge.copy(fontFeatureSettings = TabularFigures),
    headlineMedium = headlineMedium.copy(fontFeatureSettings = TabularFigures),
    headlineSmall = headlineSmall.copy(fontFeatureSettings = TabularFigures),
    titleLarge = titleLarge.copy(fontFeatureSettings = TabularFigures),
    titleMedium = titleMedium.copy(fontFeatureSettings = TabularFigures),
    titleSmall = titleSmall.copy(fontFeatureSettings = TabularFigures),
    bodyLarge = bodyLarge.copy(fontFeatureSettings = TabularFigures),
    bodyMedium = bodyMedium.copy(fontFeatureSettings = TabularFigures),
    bodySmall = bodySmall.copy(fontFeatureSettings = TabularFigures),
    labelLarge = labelLarge.copy(fontFeatureSettings = TabularFigures),
    labelMedium = labelMedium.copy(fontFeatureSettings = TabularFigures),
    labelSmall = labelSmall.copy(fontFeatureSettings = TabularFigures),
)

/** Semantic colors that Material3's scheme does not cover. */
@Immutable
data class LedgeraColors(
    val income: Color,
    val expense: Color,
    val warning: Color,
    val onWarningContainer: Color,
    val warningContainer: Color,
    val success: Color,
    val muted: Color,
    /** What cards and the rows of the journal lie on. */
    val page: Color,
    /** A row of a list inside a card. */
    val row: Color,
    /** The same row when it is selected; every text color stays readable on it. */
    val rowMarked: Color,
)

internal val LocalLedgeraColors = staticCompositionLocalOf { LedgeraThemes.default.light.ledgera }

/** Access point for Ledgera-specific theme values, next to [MaterialTheme]. */
object Ledgera {
    val colors: LedgeraColors
        @Composable
        @ReadOnlyComposable
        get() = LocalLedgeraColors.current

    val spacing: LedgeraSpacing get() = LedgeraSpacing
}
