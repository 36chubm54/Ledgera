package app.ledgera.ui

/**
 * Where the person asked to save a file. The engine writes to [path]; on the desktop that is the
 * chosen file itself. Android gives no path to a chosen file, so there it is a private one that
 * [deliver] copies to the chosen place.
 */
class SaveTarget(
    val path: String,
    /** What to call the file on screen. */
    val shownAs: String = path,
    private val deliver: suspend () -> Unit = {},
    private val discard: suspend () -> Unit = {},
) {
    /** Runs [block] with the path to write to. The file counts as saved only once this returns. */
    suspend fun <T> write(block: suspend (path: String) -> T): T = try {
        block(path).also { deliver() }
    } catch (failure: Throwable) {
        runCatching { discard() }
        throw failure
    }
}
