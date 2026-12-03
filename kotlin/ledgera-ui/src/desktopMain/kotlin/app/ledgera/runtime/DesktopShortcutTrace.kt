package app.ledgera.runtime

import app.ledgera.shortcuts.ShortcutTraceEntry
import app.ledgera.shortcuts.ShortcutTraceSink
import java.nio.charset.StandardCharsets
import java.nio.file.Files
import java.nio.file.Path
import java.nio.file.StandardOpenOption.APPEND
import java.nio.file.StandardOpenOption.CREATE
import java.time.OffsetDateTime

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
        return { entry -> runCatching { append(traceFile, format(entry)) } }
    }

    private fun format(entry: ShortcutTraceEntry): String {
        val stroke = entry.stroke?.toString() ?: "unmapped"
        val binding = entry.binding?.let { "${it.id}:${it.label}" } ?: "unresolved"
        val context = entry.context
        return listOf(
            OffsetDateTime.now().toString(),
            "key=${entry.rawKey ?: "-"}",
            "stroke=$stroke",
            "section=${context.section.name}",
            "modal=${context.modalOpen}",
            "scope=${context.activeScope.name}",
            "input=${context.inputKind.name}",
            "binding=$binding",
            "handled=${entry.handled}",
            "handledBy=${entry.handledBy ?: "-"}",
            "failure=${entry.failure ?: "-"}",
        ).joinToString("\t")
    }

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
