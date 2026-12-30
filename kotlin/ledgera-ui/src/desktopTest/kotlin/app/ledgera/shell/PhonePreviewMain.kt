package app.ledgera.shell

import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Surface
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.ExperimentalComposeUiApi
import androidx.compose.ui.ImageComposeScene
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.PointerEventType
import androidx.compose.ui.input.pointer.PointerType
import androidx.compose.ui.unit.Density
import app.ledgera.bridge.RustEngineAdapter
import app.ledgera.localization.AppLanguage
import app.ledgera.localization.AppLocalization
import app.ledgera.localization.LocalAppLocalization
import app.ledgera.localization.RegionFormatRuntime
import app.ledgera.localization.buildLocalizationCatalogs
import app.ledgera.localization.parseLocalizationCatalog
import app.ledgera.resources.Res
import app.ledgera.settings.InMemoryCloudSettingsStore
import app.ledgera.settings.InMemorySyncSettingsStore
import app.ledgera.settings.SettingsPage
import app.ledgera.theme.AppearanceSettings
import app.ledgera.theme.LedgeraTheme
import app.ledgera.theme.LocalFullScreenForms
import app.ledgera.theme.ThemeMode
import app.ledgera.ui.LocalTouchHints
import app.ledgera.ui.TouchHints
import java.io.File
import javax.swing.SwingUtilities
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.flowOf
import kotlinx.coroutines.runBlocking

/**
 * The screens of the phone without an APK: draws the shell of a real ledger off screen and obeys
 * the lines written to a file. Arguments: ledger file, folder for commands and pictures, language,
 * width, height and font scale. Never point it at a ledger somebody uses.
 */
@OptIn(ExperimentalComposeUiApi::class)
fun main(args: Array<String>) {
    val folder = File(args[1]).also { it.mkdirs() }
    val language = AppLanguage.entries.first { it.code == args.getOrElse(2) { "ru" } }
    val width = args.getOrElse(3) { "412" }.toInt()
    val height = args.getOrElse(4) { "844" }.toInt()
    val density = Density(PREVIEW_DENSITY, args.getOrElse(5) { "1" }.toFloat())
    val region = "KZ"
    RegionFormatRuntime.regionCode = region
    val catalogs = runBlocking {
        suspend fun catalog(code: String) = parseLocalizationCatalog(Res.readBytes("files/i18n/$code.tsv"))
        buildLocalizationCatalogs(english = catalog("en"), russian = catalog("ru"), kazakh = catalog("kk"))
    }
    var appearance by mutableStateOf(AppearanceSettings(mode = ThemeMode.LIGHT))
    var reduced by mutableStateOf(false)
    lateinit var ledger: OpenLedger
    lateinit var scene: ImageComposeScene
    onUi {
        ledger = OpenLedger(
            RustEngineAdapter(args[0]),
            setupPending = false,
            LedgerSurroundings(
                syncStore = InMemorySyncSettingsStore(),
                cloudStore = InMemoryCloudSettingsStore(),
                deviceName = "Preview",
                importFiles = { null },
                distributionReserveDays = 5,
                storeDispatcher = Dispatchers.IO,
            ),
        ).also { it.start(flowOf(false)) }
        scene = ImageComposeScene((width * PREVIEW_DENSITY).toInt(), (height * PREVIEW_DENSITY).toInt(), density) {
            LedgeraTheme(appearance = appearance, phone = width < 600) {
                CompositionLocalProvider(
                    LocalAppLocalization provides AppLocalization(language, region, catalogs),
                    LocalTouchHints provides TouchHints(true) {},
                    LocalFullScreenForms provides (width < 600),
                    LocalReducedMotion provides reduced,
                ) {
                    Surface(Modifier.fillMaxSize()) {
                        AppShell(
                            ledger = ledger,
                            appearance = appearance,
                            onAppearanceChange = { appearance = it },
                            sectionBar = if (width < 600) SectionBar.Bottom else SectionBar.Side,
                            outOfSight = { true },
                        )
                    }
                }
            }
        }
    }
    val start = System.nanoTime()
    fun frames(millis: Long) {
        val until = System.nanoTime() + millis * 1_000_000
        do {
            onUi { scene.render(System.nanoTime() - start).close() }
            Thread.sleep(16)
        } while (System.nanoTime() < until)
    }
    fun pointer(type: PointerEventType, x: Float, y: Float, scroll: Float = 0f) = onUi {
        scene.sendPointerEvent(
            type,
            Offset(x, y) * PREVIEW_DENSITY,
            Offset(0f, scroll),
            type = if (type == PointerEventType.Scroll) PointerType.Mouse else PointerType.Touch,
        )
    }
    val commands = File(folder, "in.txt")
    println("ready")
    while (true) {
        frames(50)
        if (!commands.exists()) continue
        val lines = commands.readLines()
        commands.delete()
        val answer = runCatching {
            lines.filter(String::isNotBlank).forEach { line ->
                val words = line.split(" ")
                when (words[0]) {
                    "open" -> onUi { ledger.navigation.open(DesktopSection.valueOf(words[1])) }
                    "page" -> onUi { ledger.shell.selectSettingsPage(SettingsPage.valueOf(words[1])) }
                    "list" -> onUi { ledger.shell.openSettingsList() }
                    "tap" -> {
                        pointer(PointerEventType.Press, words[1].toFloat(), words[2].toFloat())
                        frames(40)
                        pointer(PointerEventType.Release, words[1].toFloat(), words[2].toFloat())
                    }
                    // drag x y toX [hold]: with hold the finger stays down for a picture.
                    "drag" -> {
                        val (x, y, to) = words.drop(1).take(3).map(String::toFloat)
                        pointer(PointerEventType.Press, x, y)
                        repeat(DRAG_STEPS) {
                            frames(16)
                            pointer(PointerEventType.Move, x + (to - x) * (it + 1) / DRAG_STEPS, y)
                        }
                        frames(60)
                        if ("hold" !in words) pointer(PointerEventType.Release, to, y)
                    }
                    "release" -> pointer(PointerEventType.Release, words[1].toFloat(), words[2].toFloat())
                    "scroll" -> repeat(words[1].toInt()) {
                        pointer(PointerEventType.Scroll, width / 2f, height / 2f, words.getOrElse(2) { "1" }.toFloat())
                        frames(20)
                    }
                    "theme" -> onUi {
                        appearance = appearance.copy(mode = ThemeMode.valueOf(words[1]), trueBlack = "black" in words)
                    }
                    "motion" -> onUi { reduced = words[1] == "off" }
                    "wait" -> frames(words[1].toLong())
                    "shot" -> {
                        if (words.size < 3) frames(700)
                        onUi {
                            scene.render(System.nanoTime() - start).use { image ->
                                File(folder, "${words[1]}.png").writeBytes(checkNotNull(image.encodeToData()).bytes)
                            }
                        }
                    }
                    "quit" -> {
                        onUi { scene.close() }
                        File(folder, "out.txt").writeText("bye")
                        kotlin.system.exitProcess(0)
                    }
                    else -> error("unknown command ${words[0]}")
                }
            }
            "ok"
        }.getOrElse { it.stackTraceToString() }
        File(folder, "out.txt").writeText(answer)
    }
}

private const val PREVIEW_DENSITY = 2f
private const val DRAG_STEPS = 12

private fun onUi(block: () -> Unit) = SwingUtilities.invokeAndWait(block)
