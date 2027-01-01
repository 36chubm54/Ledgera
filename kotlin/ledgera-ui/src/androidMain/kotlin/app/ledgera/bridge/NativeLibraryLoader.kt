package app.ledgera.bridge

/** The engine is packed in the APK, and the system finds it by name. */
internal object NativeLibraryLoader {
    private val warm by lazy { warmUpEngine() }

    fun ensureAvailable() = warm
}
