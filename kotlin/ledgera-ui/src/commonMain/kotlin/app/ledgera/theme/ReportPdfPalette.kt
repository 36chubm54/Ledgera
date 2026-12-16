package app.ledgera.theme

import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.toArgb
import app.ledgera.model.ReportPdfPalette

/**
 * Colors for the PDF statement: always the light palette of the theme, because a report is read
 * on white paper or in a viewer whatever mode the app is in. Cards and striped rows use the
 * low surface container so they stay a faint tint over the white page.
 */
fun LedgeraColorTheme.reportPdfPalette(): ReportPdfPalette {
    val material = light.material
    val ledgera = light.ledgera
    return ReportPdfPalette(
        primary = material.primary.toHex(),
        onPrimary = material.onPrimary.toHex(),
        primaryContainer = material.primaryContainer.toHex(),
        onPrimaryContainer = material.onPrimaryContainer.toHex(),
        surface = material.surfaceContainerLow.toHex(),
        surfaceVariant = material.surfaceVariant.toHex(),
        onSurface = material.onSurface.toHex(),
        onSurfaceVariant = material.onSurfaceVariant.toHex(),
        outline = material.outline.toHex(),
        outlineVariant = material.outlineVariant.toHex(),
        income = ledgera.income.toHex(),
        expense = ledgera.expense.toHex(),
    )
}

/** `#RRGGBB`, dropping alpha: the PDF has no transparency in its palette. */
internal fun Color.toHex(): String =
    "#" + (toArgb() and 0xFFFFFF).toString(16).uppercase().padStart(6, '0')
