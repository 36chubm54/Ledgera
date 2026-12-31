package app.ledgera.shell

import app.ledgera.theme.isPhoneWindow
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
import androidx.compose.ui.InternalComposeUiApi
import androidx.compose.ui.semantics.SemanticsActions
import androidx.compose.ui.semantics.SemanticsNode
import androidx.compose.ui.semantics.SemanticsProperties
import androidx.compose.ui.semantics.getOrNull
import androidx.compose.ui.text.AnnotatedString
import androidx.compose.ui.text.TextLayoutResult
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
@OptIn(ExperimentalComposeUiApi::class, InternalComposeUiApi::class)
fun main(args: Array<String>) {
    val folder = File(args[1]).also { it.mkdirs() }
    val language = AppLanguage.entries.first { it.code == args.getOrElse(2) { "ru" } }
    val width = args.getOrElse(3) { "412" }.toInt()
    val height = args.getOrElse(4) { "844" }.toInt()
    val density = Density(PREVIEW_DENSITY, args.getOrElse(5) { "1" }.toFloat())
    val region = System.getProperty("preview.region") ?: "KZ"
    RegionFormatRuntime.regionCode = region
    val catalogs = runBlocking {
        suspend fun catalog(code: String) = parseLocalizationCatalog(Res.readBytes("files/i18n/$code.tsv"))
        buildLocalizationCatalogs(english = catalog("en"), russian = catalog("ru"), kazakh = catalog("kk"))
    }
    var appearance by mutableStateOf(AppearanceSettings(mode = ThemeMode.LIGHT))
    var reduced by mutableStateOf(false)
    val regions = app.ledgera.localization.DesktopLocalizationPreferences.regionOptions(language, region)
    lateinit var ledger: OpenLedger
    lateinit var scene: ImageComposeScene
    onUi {
        ledger = OpenLedger(
            RustEngineAdapter(args[0]),
            setupPending = System.getProperty("preview.setup") != null,
            LedgerSurroundings(
                syncStore = InMemorySyncSettingsStore(),
                cloudStore = InMemoryCloudSettingsStore(),
                deviceName = "Preview",
                // -Dledgera.preview.viewOnly=true: a profile in the archive.
                viewOnly = System.getProperty("ledgera.preview.viewOnly") == "true",
                importFiles = { null },
                distributionReserveDays = 5,
                storeDispatcher = Dispatchers.IO,
            ),
        ).also { it.start(flowOf(false)) }
        scene = ImageComposeScene((width * PREVIEW_DENSITY).toInt(), (height * PREVIEW_DENSITY).toInt(), density) {
            LedgeraTheme(appearance = appearance, phone = isPhoneWindow(width, height)) {
                CompositionLocalProvider(
                    LocalAppLocalization provides AppLocalization(language, region, catalogs),
                    LocalTouchHints provides TouchHints(true) {},
                    LocalFullScreenForms provides isPhoneWindow(width, height),
                    LocalReducedMotion provides reduced,
                ) {
                    Surface(Modifier.fillMaxSize(), color = app.ledgera.theme.Ledgera.colors.page) {
                        AppShell(
                            ledger = ledger,
                            appearance = appearance,
                            onAppearanceChange = { appearance = it },
                            sectionBar = if (isPhoneWindow(width, height)) SectionBar.Bottom else SectionBar.Side,
                            outOfSight = { true },
                            regionOptions = regions,
                            onDistributionReserveDaysChange = {},
                            onLanguageChange = {},
                            onRegionChange = {},
                            operationsFileActions = NoOperationsFileActions,
                            mandatoryFileActions = NoMandatoryFileActions,
                            reportsFileActions = NoReportsFileActions,
                            settingsFileActions = NoSettingsFileActions,
                        )
                        if (System.getProperty("preview.setup") != null) {
                            app.ledgera.settings.InitialSetupWizard(
                                ledger.engine, app.ledgera.localization.regionCurrency(region), language, region, regions, {}, {}, appearance,
                                { appearance = it }, ledger.sync, NoSettingsFileActions,
                                ledger.account, canProtect = true, onCompleted = {},
                            )
                        }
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
    fun layers(): List<List<SemanticsNode>> = scene.semanticsOwners.map { owner ->
        fun all(node: SemanticsNode): List<SemanticsNode> = listOf(node) + node.children.flatMap(::all)
        all(owner.unmergedRootSemanticsNode)
    }.filter { it.size > 1 }
    fun words(node: SemanticsNode): String = listOfNotNull(
        node.config.getOrNull(SemanticsProperties.Text)?.joinToString(" ") { it.text },
        node.config.getOrNull(SemanticsProperties.EditableText)?.text?.let { "[$it]" },
        node.config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString(" ")?.let { "<$it>" },
    ).joinToString(" ")
    fun deep(node: SemanticsNode): String =
        (listOf(words(node)) + node.children.map(::deep)).filter(String::isNotBlank).joinToString(" ")
    fun box(node: SemanticsNode) = node.boundsInWindow.let { b ->
        listOf(b.left, b.top, b.width, b.height).joinToString(",") { (it / PREVIEW_DENSITY).toInt().toString() }
    }
    // The nth node of the front layer that says this, exactly or in part.
    fun find(text: String, nth: Int): SemanticsNode {
        val front = layers().asReversed()
        val hits = front.firstNotNullOfOrNull { layer ->
            layer.filter { words(it).trim('<', '>') == text }.ifEmpty { layer.filter { text in words(it) } }.ifEmpty { null }
        } ?: error("nothing says $text; front: " + front.first().joinToString("|", transform = ::words))
        return hits[nth.coerceAtMost(hits.size - 1)]
    }
    fun press(node: SemanticsNode) {
        var target: SemanticsNode? = node
        while (target != null && SemanticsActions.OnClick !in target.config) target = target.parent
        checkNotNull(target) { "not clickable: ${words(node)}" }.config[SemanticsActions.OnClick].action?.invoke()
    }
    fun lint(): List<String> = layers().last().flatMap { node ->
        buildList {
            val say = deep(node)
            val at = box(node)
            if (SemanticsActions.OnClick in node.config && node.boundsInWindow.width > 0) {
                val (w, h) = node.size.width / PREVIEW_DENSITY to node.size.height / PREVIEW_DENSITY
                if (w < 40 || h < 40) add("SMALL ${w.toInt()}x${h.toInt()} \"$say\" @$at")
                if (say.isBlank()) add("NAMELESS ${node.config.getOrNull(SemanticsProperties.Role)} @$at")
            }
            node.config.getOrNull(SemanticsActions.GetTextLayoutResult)?.let { get ->
                val results = mutableListOf<TextLayoutResult>()
                get.action?.invoke(results)
                results.firstOrNull()?.let { layout ->
                    val text = layout.layoutInput.text.text
                    val last = layout.lineCount - 1
                    val wide = (0..last).any { layout.getLineRight(it) - layout.getLineLeft(it) > layout.size.width + 2 }
                    val tall = layout.multiParagraph.height > layout.size.height + 4
                    if (layout.isLineEllipsized(last) || wide || tall) add("CUT \"$text\" @$at")
                    for (line in 0 until layout.lineCount - 1) {
                        val end = layout.getLineEnd(line)
                        if (end in 1 until text.length && text[end - 1].isLetterOrDigit() && text[end].isLetterOrDigit()) {
                            add("BROKEN \"${text.take(end)}|${text.drop(end)}\" @$at")
                        }
                    }
                }
            }
            val own = node.config.getOrNull(SemanticsProperties.Text)?.joinToString(" ") { it.text }.orEmpty() +
                node.config.getOrNull(SemanticsProperties.ContentDescription)?.joinToString(" ").orEmpty()
            if (language != AppLanguage.ENGLISH && Regex("[A-Za-z]{4,}").containsMatchIn(own)) add("LATIN \"$own\" @$at")
        }
    }.distinct()
    val commands = File(folder, "in.txt")
    println("ready")
    while (true) {
        frames(50)
        if (!commands.exists()) continue
        val lines = commands.readLines()
        commands.delete()
        val said = StringBuilder()
        val answer = runCatching {
            lines.filter(String::isNotBlank).flatMap { it.split(" ; ") }.forEach { line -> runCatching {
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
                    "click" -> {
                        val nth = words.last().removePrefix("#").toIntOrNull().takeIf { words.last().startsWith("#") }
                        val text = words.drop(1).dropLast(if (nth == null) 0 else 1).joinToString(" ")
                        val shown = AppLocalization(language, region, catalogs).text(text)
                        onUi { press(find(shown, nth ?: 0)) }
                        frames(500)
                    }
                    // type nth text
                    "type" -> {
                        onUi {
                            layers().last().filter { SemanticsProperties.EditableText in it.config }[words[1].toInt()]
                                .config[SemanticsActions.SetText].action?.invoke(AnnotatedString(words.drop(2).joinToString(" ")))
                        }
                        frames(300)
                    }
                    // Closes what lies over the screen: the way out of a dialog, or a touch beside a menu.
                    "home" -> repeat(3) {
                        if (onUiGet { layers().size } > 1) {
                            val left = listOf("Cancel", "Close", "OK").map { AppLocalization(language, region, catalogs).text(it) }
                            val button = onUiGet { layers().last().firstOrNull { words(it) in left } }
                            if (button != null) onUi { press(button) } else {
                                pointer(PointerEventType.Press, 3f, 3f)
                                frames(40)
                                pointer(PointerEventType.Release, 3f, 3f)
                            }
                            frames(400)
                        }
                    }
                    "dump" -> onUi {
                        File(folder, "dump.txt").appendText("== ${words.getOrElse(1) { "" }}\n")
                        layers().last().forEach {
                            val text = words(it)
                            val click = if (SemanticsActions.OnClick in it.config) "*" else ""
                            if (text.isNotBlank() || click != "") File(folder, "dump.txt").appendText("$click$text @${box(it)}\n")
                        }
                    }
                    "lint" -> onUi { File(folder, "lint.txt").appendText("== ${words[1]}\n" + lint().joinToString("") { "$it\n" }) }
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
                        File(folder, "out.txt").writeText("$said bye")
                        kotlin.system.exitProcess(0)
                    }
                    else -> error("unknown command ${words[0]}")
                } }.onFailure { said.append("ERR $line: ${(it.cause ?: it).toString().take(300)}\n") }
            }
            said.append("ok").toString()
        }.getOrElse { "$said\n" + it.stackTraceToString().take(5000) }
        File(folder, "out.txt").writeText(answer)
    }
}

private const val PREVIEW_DENSITY = 2f
private const val DRAG_STEPS = 12

private fun <T> onUiGet(block: () -> T): T {
    var got: T? = null
    onUi { got = block() }
    @Suppress("UNCHECKED_CAST")
    return got as T
}

private fun onUi(block: () -> Unit) = SwingUtilities.invokeAndWait(block)
