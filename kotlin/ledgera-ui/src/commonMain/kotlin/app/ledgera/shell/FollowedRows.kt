package app.ledgera.shell

import app.ledgera.bridge.KeyedRow
import app.ledgera.bridge.LedgerSource

/**
 * The rows of the [before] list, read at the ledger revision [since], in the [now] list:
 * a change can give their local ids to other rows.
 */
class FollowedRows<T : Any>(
    before: List<T>,
    private val since: Long,
    now: List<T>,
    private val engine: LedgerSource,
    private val kind: KeyedRow,
    private val idOf: (T) -> Long,
    private val keyOf: (T) -> String?,
    /** What tells a row without a uuid from another one that took its id. */
    private val looksOf: (T) -> Any?,
) {
    private val beforeById by lazy { before.associateBy(idOf) }
    private val nowById by lazy { now.associateBy(idOf) }
    private val nowByKey by lazy { now.filter { keyOf(it) != null }.associateBy(keyOf) }

    /** The row that had [id], also when its content changed since; null when it is gone. */
    fun latest(id: Long): T? {
        val key = beforeById[id]?.let(keyOf)
        if (key != null && !key.startsWith(LOCAL_KEY_PREFIX)) return nowByKey[key]
        val moved = engine.currentRowKey(kind, "$LOCAL_KEY_PREFIX$id", since)
        return moved?.removePrefix(LOCAL_KEY_PREFIX)?.toLongOrNull()?.let(nowById::get)
    }

    /** [latest] for a mark to delete by: never another row that merely took the id. */
    fun same(id: Long): T? {
        val was = beforeById[id] ?: return null
        val byUuid = keyOf(was)?.startsWith(LOCAL_KEY_PREFIX) == false
        return latest(id)?.takeIf { byUuid || looksOf(it) == looksOf(was) }
    }
}
