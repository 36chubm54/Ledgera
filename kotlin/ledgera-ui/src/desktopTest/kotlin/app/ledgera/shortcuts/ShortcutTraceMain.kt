package app.ledgera.shortcuts

import java.io.File

fun main() {
    val results = ShortcutRegistry().selfCheck()
    results.forEach { result ->
        println("${if (result.passed) "PASS" else "FAIL"}\t${result.name}\t${result.details}")
    }
    val reportPath = System.getProperty("ledgera.hotkeys.trace.report")
    if (!reportPath.isNullOrBlank()) {
        val report = File(reportPath)
        report.parentFile?.mkdirs()
        report.writeText(
            results.joinToString(System.lineSeparator()) { result ->
                "${if (result.passed) "PASS" else "FAIL"}\t${result.name}\t${result.details}"
            } + System.lineSeparator(),
        )
        println("Report: ${report.absolutePath}")
    }
    check(results.all { it.passed }) { "Hotkey self-check failed" }
}
