package app.ledgera.runtime

import android.app.Activity
import android.app.NotificationManager
import android.app.job.JobInfo
import android.app.job.JobScheduler
import android.content.ComponentName
import kotlin.test.AfterTest
import kotlin.test.BeforeTest
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertNotNull
import kotlin.test.assertNull
import kotlin.test.assertTrue
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.RuntimeEnvironment
import org.robolectric.Shadows.shadowOf

@RunWith(RobolectricTestRunner::class)
class AndroidBackgroundTest {
    private val context = RuntimeEnvironment.getApplication()
    private val scheduler = context.getSystemService(JobScheduler::class.java)
    private val settings by lazy { AndroidSettings(context) }
    private val profile by lazy { AndroidProfileSettings(settings, LedgerProfileId.First) }
    private val background by lazy {
        AndroidBackground(
            context,
            settings,
            AndroidEntryPoints(ComponentName(context, "app.ledgera.Round"), Activity::class.java, notificationIcon = 1),
        )
    }

    @BeforeTest
    fun connect() {
        FakeAndroidKeyStore.install()
        AndroidSecretStore.connect(context)
    }

    @AfterTest
    fun disconnect() = FakeAndroidKeyStore.remove()

    private fun round(): JobInfo? = scheduler.allPendingJobs.singleOrNull()

    @Test
    fun theSystemWakesTheAppOnlyWhenThereIsSomethingToDo() {
        settings.notifications = false
        background.schedule(profile)
        assertNull(round())

        profile.sync.setEnabled(true)
        background.schedule(profile)
        val round = assertNotNull(round())
        assertTrue(round.isPeriodic && round.isPersisted && round.isRequireBatteryNotLow)

        settings.backgroundWork = false
        background.schedule(profile)
        assertNull(round())
    }

    @Test
    fun notificationsAloneNeedTheRoundsUnlessTheSystemForbidsThem() {
        val manager = shadowOf(context.getSystemService(NotificationManager::class.java))
        settings.notifications = true
        manager.setNotificationsEnabled(false)
        background.schedule(profile)
        assertNull(round())
        manager.setNotificationsEnabled(true)
        background.schedule(profile)
        assertNotNull(round())
    }

    /** Each time the app is left it asks again; the hour must not start over. */
    @Test
    fun aRoundThatIsPlannedStays() {
        profile.sync.setEnabled(true)
        background.schedule(profile)
        val planned = round()
        background.schedule(profile)
        assertEquals(planned, round())
        assertTrue(planned === round())
    }
}
