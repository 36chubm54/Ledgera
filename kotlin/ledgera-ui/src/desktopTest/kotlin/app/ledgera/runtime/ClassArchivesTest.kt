package app.ledgera.runtime

import java.io.File
import java.nio.file.Files
import kotlin.test.AfterTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertTrue

class ClassArchivesTest {
    private val directory = Files.createTempDirectory("ledgera-archives").toFile()

    @AfterTest
    fun cleanUp() {
        directory.listFiles().orEmpty().forEach { it.setWritable(true) }
        directory.deleteRecursively()
    }

    private fun file(name: String) = File(directory, name).apply { writeText("x") }

    @Test
    fun deletesOnlyArchivesOfEarlierBuilds() {
        val current = file("ledgera-0a1b2c.jsa")
        val stale = file("ledgera-ffee00.jsa").apply { setReadOnly() }
        val others = listOf(file("classes.jsa"), file("ledgera.db"), file("ledgera-ui-desktop-ffee00.jar"))

        assertEquals(listOf(stale), ClassArchives.deleteStale(current))

        assertTrue(!stale.exists())
        assertTrue((others + current).all { it.exists() })
    }

    @Test
    fun recordsWhenTheArchiveIsMissingOrCutShort() {
        val archive = File(directory, "ledgera-0a1b2c.jsa")
        assertTrue(ClassArchives.needsRecording(archive))

        archive.writeBytes(byteArrayOf(1, 2, 3, 4, 5))
        assertFalse(ClassArchives.needsRecording(archive))

        archive.writeBytes(ByteArray(64))
        archive.setReadOnly()
        assertTrue(ClassArchives.needsRecording(archive))
        assertFalse(archive.exists())
    }

    @Test
    fun recordsWithoutTheSplashImage() {
        val command = ClassArchives.recordingCommand("app/ledgera-0a1b2c.jsa")

        assertTrue(command.first().endsWith("javaw.exe"), "a console or the launcher would show a window")
        assertTrue(command.none { it.startsWith("-splash") })
        assertTrue("-XX:SharedArchiveFile=app/ledgera-0a1b2c.jsa" in command)
        assertEquals(System.getProperty("java.class.path"), command[command.indexOf("-cp") + 1])
    }

    @Test
    fun listedAppClassesStillExist() {
        val loader = ClassArchives::class.java.classLoader
        val text = loader.getResourceAsStream(ClassArchives.RESOURCE)?.use { it.readBytes().decodeToString() }
        val names = StartupClassPreloader.classNames(assertNotNull(text))
        assertTrue(names.size > 1000, "the list looks truncated: ${names.size} classes")

        val app = names.filter { it.startsWith("app.ledgera.") }
        val missing = app.filter { runCatching { Class.forName(it, false, loader) }.isFailure }
        // Skipped at run time, so a few are fine; many mean the list needs a refresh.
        assertTrue(
            missing.size < app.size / 5,
            "Refresh ${ClassArchives.RESOURCE} with tools/capture-startup-classes.ps1: ${missing.take(20)}",
        )
    }
}
