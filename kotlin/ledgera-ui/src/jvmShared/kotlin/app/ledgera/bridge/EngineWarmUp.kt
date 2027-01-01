package app.ledgera.bridge

import app.ledgera.engine.RustBuffer

/**
 * Passes one buffer to the engine and back before several threads use it at once.
 *
 * JNA keeps one description of a structure for the whole process, and libffi completes it during
 * the first call without a lock (java-native-access/jna#1752, still in 5.19.1). A second thread
 * that calls at that moment passes a wrong pointer, and the app crashes as it starts. Call this
 * under a lock, before any other use of the engine.
 */
internal fun warmUpEngine() {
    RustBuffer.free(RustBuffer.alloc(1UL))
}
