package app.ledgera.validation

import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

actual fun currentLedgerDate(): LedgerDate {
    val today = LocalDate.now()
    return LedgerDate(year = today.year, month = today.monthValue, day = today.dayOfMonth)
}

actual fun currentUtcTimestamp(): String = Instant.now().toString()

actual fun currentEpochSeconds(): Long = Instant.now().epochSecond

actual fun epochSecondsOf(utcTimestamp: String): Long? =
    runCatching { Instant.parse(utcTimestamp.trim()).epochSecond }.getOrNull()

actual fun localMoment(epochSeconds: Long): LocalMoment {
    val local = Instant.ofEpochSecond(epochSeconds).atZone(ZoneId.systemDefault())
    return LocalMoment(
        date = LedgerDate(year = local.year, month = local.monthValue, day = local.dayOfMonth),
        minuteOfDay = local.hour * 60 + local.minute,
    )
}
