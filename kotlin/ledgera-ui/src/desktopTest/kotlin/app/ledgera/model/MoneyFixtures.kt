package app.ledgera.model

import java.math.BigDecimal
import java.math.RoundingMode

/** Test-only: a decimal text such as `"10"` or `"-0.05"` as [Money], rounded half-up to cents. */
fun money(text: String, currency: String = "KZT"): Money =
    Money(BigDecimal(text.trim().replace(',', '.')).setScale(2, RoundingMode.HALF_UP).movePointRight(2).longValueExact(), currency)
