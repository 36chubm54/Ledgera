package app.ledgera.settings

import androidx.compose.ui.unit.Dp
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Checkbox
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import app.ledgera.localization.LText
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.theme.AppearanceSettings
import app.ledgera.theme.Ledgera
import app.ledgera.theme.LedgeraColorTheme
import app.ledgera.theme.LedgeraSpacing
import app.ledgera.theme.LedgeraThemes
import app.ledgera.theme.ThemeMode
import app.ledgera.theme.ThemePalette
import app.ledgera.theme.localizedLabel
import app.ledgera.theme.palette
import app.ledgera.ui.vividExpense
import app.ledgera.ui.vividIncome

private val ThemeCardWidth = 208.dp
private val ThemeCardGap = LedgeraSpacing.lg

/** Two to a line where the usual size leaves half of a phone empty. */
internal fun themeCardWidth(room: Dp): Dp =
    if (room >= ThemeCardWidth * 2 + ThemeCardGap) ThemeCardWidth else (room - ThemeCardGap) / 2
private val ThemePreviewHeight = 92.dp

/**
 * Settings → Appearance: mode chips, the pure black option, and a grid of theme cards. Every card
 * shows the theme's light palette on the left half and its dark palette on the right half.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun AppearanceSection(
    appearance: AppearanceSettings,
    onAppearanceChange: (AppearanceSettings) -> Unit,
) {
    val localization = LocalAppLocalization.current
    app.ledgera.ui.LedgeraCard(modifier = Modifier.fillMaxWidth()) {
        Column(
            modifier = Modifier.padding(LedgeraSpacing.card),
            verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.md),
        ) {
            LText("Appearance", style = MaterialTheme.typography.titleMedium)
            LText(
                "Choose how Ledgera should display its colors",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )

            LText("Mode", style = MaterialTheme.typography.titleSmall)
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
                verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
            ) {
                ThemeMode.entries.forEach { option ->
                    FilterChip(
                        selected = appearance.mode == option,
                        onClick = { onAppearanceChange(appearance.copy(mode = option)) },
                        label = { Text(option.localizedLabel(localization)) },
                    )
                }
            }
            TrueBlackOption(appearance = appearance, onAppearanceChange = onAppearanceChange)

            LText("Color theme", style = MaterialTheme.typography.titleSmall)
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val width = themeCardWidth(maxWidth)
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(ThemeCardGap),
                    verticalArrangement = Arrangement.spacedBy(ThemeCardGap),
                ) {
                    LedgeraThemes.all.forEach { theme ->
                        ThemeCard(
                            theme = theme,
                            selected = appearance.theme.id == theme.id,
                            trueBlack = appearance.trueBlack,
                            width = width,
                            onClick = { onAppearanceChange(appearance.copy(themeId = theme.id)) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun TrueBlackOption(
    appearance: AppearanceSettings,
    onAppearanceChange: (AppearanceSettings) -> Unit,
) {
    val enabled = appearance.trueBlackAvailable
    Row(
        modifier = Modifier
            .clip(MaterialTheme.shapes.small)
            .toggleable(
                value = appearance.trueBlack,
                enabled = enabled,
                role = Role.Checkbox,
                onValueChange = { onAppearanceChange(appearance.copy(trueBlack = it)) },
            )
            .alpha(if (enabled) 1f else 0.38f),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Checkbox(checked = appearance.trueBlack, onCheckedChange = null, enabled = enabled)
        Spacer(Modifier.width(LedgeraSpacing.sm))
        Column {
            LText("Pure black background", style = MaterialTheme.typography.bodyMedium)
            LText(
                "Turns off unlit pixels on OLED screens. Works in dark mode.",
                style = MaterialTheme.typography.bodySmall,
                color = Ledgera.colors.muted,
            )
        }
    }
}

@Composable
private fun ThemeCard(
    theme: LedgeraColorTheme,
    selected: Boolean,
    trueBlack: Boolean,
    width: Dp,
    onClick: () -> Unit,
) {
    val localization = LocalAppLocalization.current
    val shape = MaterialTheme.shapes.medium
    val borderColor = if (selected) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.outlineVariant
    Column(
        modifier = Modifier
            .width(width)
            .clip(shape)
            .selectable(selected = selected, role = Role.RadioButton, onClick = onClick)
            .padding(LedgeraSpacing.xs),
        verticalArrangement = Arrangement.spacedBy(LedgeraSpacing.sm),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(ThemePreviewHeight)
                .clip(shape)
                .border(BorderStroke(if (selected) 2.dp else 1.dp, borderColor), shape),
        ) {
            MiniWindow(theme.palette(dark = false), Modifier.weight(1f).fillMaxHeight())
            MiniWindow(theme.palette(dark = true, trueBlack = trueBlack), Modifier.weight(1f).fillMaxHeight())
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            if (selected) {
                Box(Modifier.size(8.dp).background(MaterialTheme.colorScheme.primary, CircleShape))
                Spacer(Modifier.width(LedgeraSpacing.sm))
            }
            Text(
                theme.localizedLabel(localization),
                style = MaterialTheme.typography.bodyMedium,
                fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
            )
        }
    }
}

/** A tiny sketch of the app window: side rail, one card with text lines, income/expense dots, accent button. */
@Composable
private fun MiniWindow(palette: ThemePalette, modifier: Modifier = Modifier) {
    val scheme = palette.material
    val darkSurface = scheme.surface.luminance() < 0.5f
    val incomeColor = vividIncome(palette.ledgera.income, darkSurface)
    val expenseColor = vividExpense(palette.ledgera.expense, palette.ledgera.income, darkSurface)
    Row(modifier.background(scheme.background)) {
        Column(
            modifier = Modifier.width(16.dp).fillMaxHeight().background(scheme.surfaceContainer).padding(top = 8.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(5.dp),
        ) {
            Box(Modifier.size(width = 8.dp, height = 4.dp).background(scheme.secondaryContainer, CircleShape))
            Box(Modifier.size(width = 6.dp, height = 3.dp).background(scheme.onSurfaceVariant.copy(alpha = 0.5f), CircleShape))
            Box(Modifier.size(width = 6.dp, height = 3.dp).background(scheme.onSurfaceVariant.copy(alpha = 0.5f), CircleShape))
        }
        Column(Modifier.weight(1f).padding(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            val cardShape = RoundedCornerShape(4.dp)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(cardShape)
                    .background(scheme.surfaceContainerHighest)
                    .border(1.dp, scheme.outlineVariant, cardShape)
                    .padding(5.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Box(Modifier.fillMaxWidth(0.7f).height(4.dp).background(scheme.onSurface, CircleShape))
                Box(Modifier.fillMaxWidth(0.45f).height(3.dp).background(palette.ledgera.muted, CircleShape))
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(6.dp).background(incomeColor, CircleShape))
                    Box(Modifier.width(14.dp).height(3.dp).background(incomeColor, CircleShape))
                }
                Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
                    Box(Modifier.size(6.dp).background(expenseColor, CircleShape))
                    Box(Modifier.width(14.dp).height(3.dp).background(expenseColor, CircleShape))
                }
            }
            Box(
                Modifier
                    .width(30.dp)
                    .height(10.dp)
                    .background(scheme.primary, RoundedCornerShape(5.dp))
                    .align(Alignment.End),
            )
        }
    }
}
