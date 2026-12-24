package app.ledgera.runtime

import app.ledgera.shortcuts.ShortcutKey
import app.ledgera.shortcuts.ShortcutTraceEntry
import app.ledgera.shortcuts.ShortcutTraceSink
import java.nio.charset.StandardCharsets
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardOpenOption.APPEND
import java.nio.file.StandardOpenOption.CREATE
import java.time.OffsetDateTime
import java.util.concurrent.Executors

/**
 * An optional log of keyboard shortcuts for bug reports. It names shortcuts and keys that type
 * nothing; what the user types (amounts, descriptions, codes) never gets into it.
 */
object DesktopShortcutTrace {
    private const val ENABLED_PROPERTY = "ledgera.trace.hotkeys"
    private const val FILE_PROPERTY = "ledgera.trace.hotkeys.file"
    private const val ENABLED_ENV = "LEDGERA_TRACE_HOTKEYS"
    private const val FILE_ENV = "LEDGERA_TRACE_HOTKEYS_FILE"

    fun sink(): ShortcutTraceSink {
        val enabled = System.getProperty(ENABLED_PROPERTY).toBoolean() ||
            System.getenv(ENABLED_ENV).toBoolean()
        if (!enabled) return {}

        val defaultTraceFile = Path.of(
            System.getProperty("java.io.tmpdir"),
            "ledgera-hotkeys-trace.log",
        )
        val traceFile = Path.of(
            System.getProperty(FILE_PROPERTY).orEmpty().ifBlank {
                System.getenv(FILE_ENV).orEmpty().ifBlank { defaultTraceFile.toString() }
            },
        ).toAbsolutePath()
        runCatching {
            traceFile.parent?.let(Files::createDirectories)
            append(traceFile, "# Ledgera hotkey trace started ${OffsetDateTime.now()}")
        }
        // Off the UI thread, in order: a slow disk must not hold up typing.
        val writer = Executors.newSingleThreadExecutor { task ->
            Thread(task, "ledgera-hotkey-trace").apply { isDaemon = true }
        }
        return { entry ->
            val line = format(entry)
            writer.execute { runCatching { append(traceFile, line) } }
        }
    }

    internal fun format(entry: ShortcutTraceEntry): String {
        val named = entry.namesNoTypedKey()
        val stroke = entry.stroke?.toString()?.takeIf { named } ?: "not-shown"
        val binding = entry.binding?.let { "${it.id}:${it.label}" } ?: "unresolved"
        val context = entry.context
        return listOf(
            OffsetDateTime.now().toString(),
            "key=${entry.rawKey?.takeIf { named } ?: "-"}",
            "stroke=$stroke",
            "section=${context.section.name}",
            "modal=${context.modalOpen}",
            "scope=${context.activeScope.name}",
            "input=${context.inputKind.name}",
            "binding=$binding",
            "handled=${entry.handled}",
            "handledBy=${entry.handledBy ?: "-"}",
            "failure=${entry.failure?.let { if (named) it else it.substringBefore(' ') } ?: "-"}",
        ).joinToString("\t")
    }

    /** A shortcut, or a key that types nothing. Ctrl+Alt is AltGr on many layouts and types too. */
    private fun ShortcutTraceEntry.namesNoTypedKey(): Boolean {
        val pressed = stroke ?: return false
        return binding != null || pressed.key in SILENT_KEYS || pressed.meta || pressed.ctrl != pressed.alt
    }

    private val SILENT_KEYS = setOf(
        ShortcutKey.F1, ShortcutKey.F2, ShortcutKey.F5, ShortcutKey.ENTER, ShortcutKey.ESCAPE, ShortcutKey.DELETE,
        ShortcutKey.HOME, ShortcutKey.END, ShortcutKey.UP, ShortcutKey.DOWN, ShortcutKey.LEFT, ShortcutKey.RIGHT,
    )

    private fun append(path: Path, line: String) {
        Files.writeString(
            path,
            "$line${System.lineSeparator()}",
            StandardCharsets.UTF_8,
            CREATE,
            APPEND,
        )
    }
}
