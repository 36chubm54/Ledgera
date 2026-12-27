package app.ledgera.shell

import app.ledgera.bridge.KeyedRow
import app.ledgera.bridge.LedgerSource

/**
 * The row a person left a place from, to find it again on the way back. [revision] is the
 * ledger's when the row was listed: without a uuid the key holds a local id, and the engine
 * knows which id the row has by now.
 */
data class PlaceRow(
    val key: String,
    /** What tells the row from another one that a different program may have put under its id. */
    val looks: List<Any?>,
    val revision: Long,
)

/** How far a tab is scrolled: the first row in view, what is cut off it, and the page around the list. */
data class ListPosition(val index: Int, val offset: Int, val page: Int = 0)

/** A tab with a marked row that Back and Forward return to. */
interface PlaceRows {
    /** The marked row, null without one or while the list is not up to date. */
    fun markedRow(): PlaceRow?

    /** Marks the row again, in the next load if the list is out of date; marks none if it is gone. */
    fun returnTo(row: PlaceRow)
}

/** The same row in [rows] as they are now, or null: never another one in its place. */
fun <T> PlaceRow.findIn(
    rows: List<T>,
    engine: LedgerSource,
    kind: KeyedRow,
    keyOf: (T) -> String?,
    looksOf: (T) -> List<Any?>,
): T? {
    val now = engine.currentRowKey(kind, key, revision) ?: return null
    val row = rows.firstOrNull { keyOf(it) == now } ?: return null
    return row.takeIf { !now.startsWith(LOCAL_KEY_PREFIX) || looksOf(it) == looks }
}

/** Marks a key that is only a local id (see the engine's `record_links`). */
const val LOCAL_KEY_PREFIX = "#"
