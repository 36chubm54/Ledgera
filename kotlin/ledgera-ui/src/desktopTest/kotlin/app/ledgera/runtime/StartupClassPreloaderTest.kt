package app.ledgera.runtime

import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

class StartupClassPreloaderTest {
    @Test
    fun classNamesSkipBlankLinesAndComments() {
        val names = StartupClassPreloader.classNames(
            """
            # header
              androidx.compose.runtime.Composer

            app.ledgera.shell.AppShellKt
            """.trimIndent(),
        )

        assertEquals(listOf("androidx.compose.runtime.Composer", "app.ledgera.shell.AppShellKt"), names)
    }

    @Test
    fun everyListedClassStillExists() {
        val loader = StartupClassPreloader::class.java.classLoader
        val text = loader.getResourceAsStream(StartupClassPreloader.RESOURCE)
            ?.use { it.readBytes().decodeToString() }
        assertTrue(text != null, "${StartupClassPreloader.RESOURCE} is missing from the classpath")
        val names = StartupClassPreloader.classNames(text)
        assertTrue(names.size > 100, "the list looks truncated: ${names.size} classes")

        val missing = names.filter { name -> runCatching { Class.forName(name, false, loader) }.isFailure }
        assertTrue(
            missing.isEmpty(),
            "Classes in ${StartupClassPreloader.RESOURCE} that no longer exist (refresh it with " +
                "tools/capture-startup-classes.ps1): ${missing.take(20)}",
        )
    }
}
