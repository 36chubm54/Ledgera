package app.ledgera

import java.net.ServerSocket
import java.nio.file.Files
import java.nio.file.Path
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue

class SingleInstanceSupportTest {
    @Test
    fun secondAcquireReturnsNullWhileFirstInstanceOwnsLock() {
        val lockPath = Files.createTempDirectory("ledgera-single-instance-test")
            .resolve("app.lock")
        val port = freeLoopbackPort()

        SingleInstanceSupport.acquire(lockPath, port, onActivate = {})!!.use {
            assertNull(SingleInstanceSupport.acquire(lockPath, freeLoopbackPort(), onActivate = {}))
        }

        SingleInstanceSupport.acquire(lockPath, port, onActivate = {})!!.close()
    }

    @Test
    fun busyActivationPortDoesNotStopTheApp() {
        val lockPath = Files.createTempDirectory("ledgera-single-instance-port").resolve("app.lock")
        ServerSocket(0, 1, java.net.InetAddress.getLoopbackAddress()).use { taken ->
            val handle = SingleInstanceSupport.acquire(lockPath, taken.localPort, onActivate = {})
            assertNotNull(handle)
            handle.close()
        }
    }

    @Test
    fun unusableLockFileDoesNotStopTheApp() {
        // A directory where the lock file should be: it cannot be opened for writing.
        val lockPath = Files.createTempDirectory("ledgera-single-instance-dir")
        val handle = SingleInstanceSupport.acquire(lockPath, freeLoopbackPort(), onActivate = {})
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
        val real = SingleInstanceSupport.defaultActivationPort(null)
        for (profile in listOf("relay", "a", "zz-9")) {
            val port = SingleInstanceSupport.defaultActivationPort(profile)
            assertNotEquals(real, port)
            assertTrue(port in 1_024..65_535)
        }
    }

    @Test
    fun activationRequestNotifiesRunningInstance() {
        val port = freeLoopbackPort()
        val activated = java.util.concurrent.CountDownLatch(1)
        val server = ActivationServer(port) {
            activated.countDown()
        }

        server.use {
            it.start()
            SingleInstanceSupport.requestActivation(port)

            assertTrue(activated.await(2, java.util.concurrent.TimeUnit.SECONDS))
        }
    }
}

private fun freeLoopbackPort(): Int =
    ServerSocket(0).use { it.localPort }
