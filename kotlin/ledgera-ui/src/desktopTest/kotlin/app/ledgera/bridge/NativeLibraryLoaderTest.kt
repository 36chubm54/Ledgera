package app.ledgera.bridge

import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

class NativeLibraryLoaderTest {
    @Test
    fun sameLibraryIsExtractedOnceAndOldBuildsAreCleanedUp() {
        val root = Files.createTempDirectory("ledgera-native-test")
        val first = NativeLibraryLoader.extractOnce(root, "libx.so", byteArrayOf(1, 2, 3))
        val again = NativeLibraryLoader.extractOnce(root, "libx.so", byteArrayOf(1, 2, 3))
        assertEquals(first, again)
        assertEquals(1, Files.list(root).use { it.count() })

        val newer = NativeLibraryLoader.extractOnce(root, "libx.so", byteArrayOf(4, 5, 6))
        assertTrue(Files.isRegularFile(newer.resolve("libx.so")))
        assertFalse(Files.exists(first))
    }
}
