package app.ledgera.theme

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
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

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
    val page = xl

    /** Gap between top-level blocks (cards) on a page. */
    val section = lg

    /** Inner padding of a card. */
    val card = lg

    /** Gap between fields in a form or rows inside a card. */
    val field = sm

    /** Gap between buttons in an action row. */
    val action = sm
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
 * - titleLarge: metric values on summary cards;
 * - titleMedium: section (card) titles;
 * - titleSmall: list row titles;
 * - bodyMedium: regular text;
 * - bodySmall: captions and hints (use [LedgeraColors.muted]);
 * - labelLarge: buttons.
 */
internal val LedgeraTypography: Typography = Typography().let { base ->
    base.copy(
        headlineSmall = base.headlineSmall.copy(fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold),
        titleLarge = base.titleLarge.copy(fontSize = 20.sp, lineHeight = 26.sp, fontWeight = FontWeight.SemiBold),
        titleMedium = base.titleMedium.copy(fontSize = 16.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold),
        titleSmall = base.titleSmall.copy(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium),
        bodyLarge = base.bodyLarge.copy(fontSize = 15.sp, lineHeight = 22.sp),
        bodyMedium = base.bodyMedium.copy(fontSize = 14.sp, lineHeight = 20.sp),
        bodySmall = base.bodySmall.copy(fontSize = 12.sp, lineHeight = 16.sp),
        labelLarge = base.labelLarge.copy(fontSize = 14.sp, lineHeight = 20.sp, fontWeight = FontWeight.Medium),
    )
}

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
)

internal val LightLedgeraColors = LedgeraColors(
    income = Color(0xFF2E7D4F),
    expense = Color(0xFFB3261E),
    warning = Color(0xFF9C6A2F),
    warningContainer = Color(0xFFFFDDB5),
    onWarningContainer = Color(0xFF321A00),
    success = Color(0xFF2E7D4F),
    muted = Color(0xFF6A675F),
)

internal val DarkLedgeraColors = LedgeraColors(
    income = Color(0xFF8FD6A8),
    expense = Color(0xFFFFB4AB),
    warning = Color(0xFFE8B776),
    warningContainer = Color(0xFF704A15),
    onWarningContainer = Color(0xFFFFDDB5),
    success = Color(0xFF8FD6A8),
    muted = Color(0xFFA9B0AA),
)

internal val LocalLedgeraColors = staticCompositionLocalOf { LightLedgeraColors }

/** Access point for Ledgera-specific theme values, next to [MaterialTheme]. */
object Ledgera {
    val colors: LedgeraColors
        @Composable
        @ReadOnlyComposable
        get() = LocalLedgeraColors.current

    val spacing: LedgeraSpacing get() = LedgeraSpacing
}
