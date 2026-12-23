package app.ledgera.bridge

import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertTrue

class RustUpdaterEngineTest {
    /** The check runs before anything else has loaded the engine, on a first launch too. */
    @Test
    fun ledgerCheckLoadsTheEngineItself() {
        val folder = Files.createTempDirectory("ledgera-updater")
        try {
            assertTrue(RustUpdaterEngine.canOpenLedger(folder.resolve("ledgera.db").toString()))
        } finally {
            folder.toFile().deleteRecursively()
        }
    }
}
