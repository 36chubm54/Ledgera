package app.ledgera

import java.nio.file.Files
import java.nio.file.Path
import java.util.concurrent.CountDownLatch
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SingleInstanceSupportTest {
    @Test
    fun secondAcquireReturnsNullWhileFirstInstanceOwnsLock() {
        val lockPath = Files.createTempDirectory("ledgera-single-instance-test")
            .resolve("app.lock")

        SingleInstanceSupport.acquire(lockPath, onActivate = {})!!.use {
            assertNull(SingleInstanceSupport.acquire(lockPath, onActivate = {}))
        }

        SingleInstanceSupport.acquire(lockPath, onActivate = {})!!.close()
    }

    @Test
    fun anUnwritableActivationFileDoesNotStopTheApp() {
        val lockPath = Files.createTempDirectory("ledgera-single-instance-file").resolve("app.lock")
        // A folder with something in it can be neither deleted nor replaced by the file.
        Files.createDirectories(SingleInstanceSupport.activationFile(lockPath).resolve("taken"))
        val handle = SingleInstanceSupport.acquire(lockPath, onActivate = {})
        assertNotNull(handle)
        handle.close()
    }

    @Test
    fun unusableLockFileDoesNotStopTheApp() {
        // A directory where the lock file should be: it cannot be opened for writing.
        val lockPath = Files.createTempDirectory("ledgera-single-instance-dir")
        val handle = SingleInstanceSupport.acquire(lockPath, onActivate = {})
        assertNotNull(handle)
        handle.close()
    }

    @Test
    fun defaultLockFileIsPerUser() {
        val noEnv: (String) -> String? = { null }
        assertEquals(
            Path.of("/run/user/1000", "ledgera", "ledgera-desktop.lock"),
            SingleInstanceSupport.defaultLockPath("Linux", { if (it == "XDG_RUNTIME_DIR") "/run/user/1000" else null }, "/home/max", "/tmp", "max"),
        )
        assertEquals(
            Path.of("/home/max", ".cache", "ledgera", "ledgera-desktop.lock"),
            SingleInstanceSupport.defaultLockPath("Linux", noEnv, "/home/max", "/tmp", "max"),
        )
        assertEquals(
            Path.of("/Users/max", "Library", "Application Support", "Ledgera", "ledgera-desktop.lock"),
            SingleInstanceSupport.defaultLockPath("Mac OS X", noEnv, "/Users/max", "/tmp", "max"),
        )
        assertEquals(
            Path.of("/tmp", "ledgera-max", "ledgera-desktop.lock"),
            SingleInstanceSupport.defaultLockPath("Linux", noEnv, "", "/tmp", "max"),
        )
    }

    @Test
    fun aTestProfileRunsNextToTheRealApp() {
        val noEnv: (String) -> String? = { null }
        assertEquals(
            Path.of("/home/max", ".cache", "ledgera", "test-profiles", "relay", "ledgera-desktop.lock"),
            SingleInstanceSupport.defaultLockPath("Linux", noEnv, "/home/max", "/tmp", "max", profile = "relay"),
        )
    }

    @Test
    fun activationReachesOnlyTheInstanceOfTheSameLock() {
        val mine = Files.createTempDirectory("ledgera-single-instance-mine").resolve("app.lock")
        val other = Files.createTempDirectory("ledgera-single-instance-other").resolve("app.lock")
        val activated = CountDownLatch(1)
        val otherActivated = AtomicBoolean()

        SingleInstanceSupport.acquire(mine) { activated.countDown() }!!.use {
            SingleInstanceSupport.acquire(other) { otherActivated.set(true) }!!.use {
                assertTrue(SingleInstanceSupport.requestActivation(mine))
                assertTrue(activated.await(2, TimeUnit.SECONDS))
                assertFalse(otherActivated.get())
            }
        }
        assertFalse(Files.exists(SingleInstanceSupport.activationFile(mine)), "a closed app leaves no port behind")
        assertFalse(SingleInstanceSupport.requestActivation(mine))
    }

    @Test
    fun aRequestWithoutTheWordIsIgnored() {
        val lockPath = Files.createTempDirectory("ledgera-single-instance-word").resolve("app.lock")
        val activated = AtomicBoolean()
        SingleInstanceSupport.acquire(lockPath) { activated.set(true) }!!.use {
            val file = SingleInstanceSupport.activationFile(lockPath)
            val (port, token) = Files.readString(file).split(' ')
            Files.writeString(file, "$port ${"0".repeat(token.length)}")
            assertTrue(SingleInstanceSupport.requestActivation(lockPath))
            Thread.sleep(300)
            assertFalse(activated.get())
        }
    }
}
