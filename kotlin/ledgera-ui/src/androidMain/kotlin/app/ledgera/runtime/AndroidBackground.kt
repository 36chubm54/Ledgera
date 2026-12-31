package app.ledgera.runtime

import android.Manifest
import android.app.Activity
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.job.JobInfo
import android.app.job.JobScheduler
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts.RequestPermission
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import app.ledgera.localization.AppLocalization
import app.ledgera.settings.BackgroundWork
import app.ledgera.shell.KnownNotices
import app.ledgera.shell.OpenLedger
import app.ledgera.shell.TrayNotice
import app.ledgera.shell.TrayNotices
import app.ledgera.shell.TraySnapshot
import app.ledgera.shell.groupKeyChanged
import java.time.LocalDateTime
import kotlinx.coroutines.flow.MutableStateFlow

/** What of the app the system has to know to wake it and to show its notifications. */
class AndroidEntryPoints(
    /** The job service that calls [AndroidLedger.backgroundRound]. */
    val round: ComponentName,
    val window: Class<out Activity>,
    val notificationIcon: Int,
)

private const val ROUND_JOB = 1
private const val ROUND_INTERVAL_MILLIS = 60 * 60_000L
private const val CHANNEL = "reminders"

/** The rounds of the app in the background and the notifications they bring. */
internal class AndroidBackground(
    private val context: Context,
    private val settings: AndroidSettings,
    private val entry: AndroidEntryPoints,
) {
    private val manager = context.getSystemService(NotificationManager::class.java)
    /** Of the profile that is open. */
    private var notices: Pair<LedgerProfileId, TrayNotices>? = null
    private var profile: AndroidProfileSettings? = null

    private data class Choice(val on: Boolean, val notifications: Boolean)

    private val choice = MutableStateFlow(read())

    private fun read() = Choice(settings.backgroundWork, settings.notifications && manager.areNotificationsEnabled())

    /** Tells the system whether to wake the app; also after sync was turned on or off. */
    fun schedule(open: AndroidProfileSettings) {
        profile = open
        schedule()
    }

    private fun schedule() {
        choice.value = read()
        val scheduler = context.getSystemService(JobScheduler::class.java) ?: return
        val needed = choice.value.on && (choice.value.notifications || profile?.sync?.isEnabled() == true)
        when {
            !needed -> scheduler.cancel(ROUND_JOB)
            // Scheduling it anew would start the hour over each time the app is left.
            scheduler.getPendingJob(ROUND_JOB) == null -> {
                val job = JobInfo.Builder(ROUND_JOB, entry.round)
                    .setPeriodic(ROUND_INTERVAL_MILLIS)
                    .setRequiresBatteryNotLow(true)
                    .setPersisted(true)
                    .build()
                scheduler.schedule(job)
            }
        }
    }

    /** The person is looking at the app: what the notifications said is on the screen. */
    fun seen() = manager.cancelAll()

    /** [localization] is read only when there is something to say. */
    suspend fun look(ledger: OpenLedger, profile: AndroidProfileSettings, visible: Boolean, localization: suspend () -> AppLocalization) {
        if (ledger.viewOnly || ledger.setupPending.value || !ledger.settled.value) return
        val payments = ledger.mandatory.pendingPayments.state.value
        val sync = ledger.sync.state.value
        val now = LocalDateTime.now()
        // Between the start of the process and that of sync it only looks as if sync were off.
        val starting = !sync.enabled && profile.sync.isEnabled()
        val notices = notices?.takeIf { it.first == profile.id }?.second
            ?: TrayNotices(profile.knownNotices).also { notices = profile.id to it }
        val news = notices.next(
            TraySnapshot(
                hidden = !visible,
                today = now.toLocalDate().toString(),
                hour = now.hour,
                waitingPayments = payments.waitingCount,
                paymentsRemindedOn = payments.remindedOn,
                replacedEdits = sync.conflictTotal.takeIf { sync.status != null },
                groupKeyChanged = if (starting) null else sync.groupKeyChanged(),
            ),
        )
        if (notices.known != profile.knownNotices) profile.knownNotices = notices.known
        if (news.isNotEmpty() && choice.value.on && read().notifications) {
            val texts = localization()
            news.forEach { show(it, texts) }
        }
    }

    private fun show(notice: TrayNotice, texts: AppLocalization) {
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, texts.text("Notifications"), NotificationManager.IMPORTANCE_DEFAULT),
        )
        val open = Intent(context, entry.window).setAction(Intent.ACTION_MAIN).addCategory(Intent.CATEGORY_LAUNCHER)
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        val text = texts.text(notice.text)
        val notification = Notification.Builder(context, CHANNEL)
            .setSmallIcon(entry.notificationIcon)
            .setContentTitle(texts.text(notice.title))
            .setContentText(text)
            .setStyle(Notification.BigTextStyle().bigText(text))
            .setContentIntent(PendingIntent.getActivity(context, 0, open, PendingIntent.FLAG_IMMUTABLE))
            .setAutoCancel(true)
            .build()
        // One of a kind: a newer one takes the place of an older one.
        manager.notify(notice.title, 0, notification)
    }

    /** The system asks once whether to allow notifications; before Android 13 it has no such question. */
    @Composable
    fun FirstQuestion() {
        val ask = rememberLauncherForActivityResult(RequestPermission()) { schedule() }
        LaunchedEffect(Unit) {
            if (settings.notificationsOffered || settings.notifications) return@LaunchedEffect
            settings.notificationsOffered = true
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU) return@LaunchedEffect
            // Refused, they stay off: the permission of the system counts as well.
            settings.notifications = true
            settings.setFlag("notifications_asked", true)
            ask.launch(Manifest.permission.POST_NOTIFICATIONS)
        }
    }

    /** The switches of the settings. Turning notifications on asks the system for its permission. */
    @Composable
    fun work(): BackgroundWork {
        val now by choice.collectAsState()
        val activity = LocalActivity.current
        val ask = rememberLauncherForActivityResult(RequestPermission()) { schedule() }
        return BackgroundWork(
            on = now.on,
            onChange = {
                settings.backgroundWork = it
                schedule()
            },
            notifications = now.notifications,
            onNotificationsChange = { on ->
                settings.notifications = on
                schedule()
                if (on && !choice.value.notifications) {
                    // Refused twice, the system does not ask any more; before Android 13 it never did.
                    val canAsk = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && activity != null &&
                        (!settings.flag("notifications_asked") ||
                            activity.shouldShowRequestPermissionRationale(Manifest.permission.POST_NOTIFICATIONS))
                    if (canAsk) {
                        settings.setFlag("notifications_asked", true)
                        ask.launch(Manifest.permission.POST_NOTIFICATIONS)
                    } else {
                        runCatching {
                            context.startActivity(
                                Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                                    .putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
                                    .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                            )
                        }
                    }
                }
            },
        )
    }
}
