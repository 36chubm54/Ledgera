package app.ledgera.runtime

/**
 * Loads the classes the first screen needs on a low-priority background thread, while the
 * window starts and the ledger opens, so the UI thread finds them loaded when it composes
 * the shell and the Operations journal instead of reading them from the jars itself.
 *
 * The names come from the classpath resource [RESOURCE] (refreshed with
 * `tools/capture-startup-classes.ps1`); a name that no longer exists is skipped. Classes are
 * only loaded, not initialized: their static initializers still run on first use, on the
 * thread that uses them, so nothing that belongs to the UI thread (AWT, Skia) runs here.
 * Nothing here may fail the app.
 */
object StartupClassPreloader {
    const val RESOURCE = "startup-classes.txt"

    @Volatile
    private var stopped = false

    /** The class names in [text]: one per line; blank lines and `#` comments are skipped. */
    fun classNames(text: String): List<String> =
        text.lineSequence()
            .map(String::trim)
            .filter { it.isNotEmpty() && !it.startsWith("#") }
            .toList()

    /** Starts the preload thread; null when the list is missing or the thread cannot start. */
    fun start(): Thread? = runCatching {
        val loader = StartupClassPreloader::class.java.classLoader
        val names = loader.getResourceAsStream(RESOURCE)
            ?.use { classNames(it.readBytes().decodeToString()) }
            ?: return null
        Thread(
            {
                for (name in names) {
                    if (stopped) break
                    try {
                        Class.forName(name, false, loader)
                    } catch (_: Throwable) {
                        // A renamed or removed class only means the list is stale.
                    }
                }
            },
            "ledgera-class-preload",
        ).apply {
            isDaemon = true
            priority = Thread.MIN_PRIORITY
            start()
        }
    }.getOrNull()

    /** The first screen is up: whatever is not loaded yet is no longer worth loading ahead. */
    fun stop() {
        stopped = true
    }
}
