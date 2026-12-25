package app.ledgera.bridge

import java.io.File
import kotlin.test.Test
import kotlin.test.assertTrue

/**
 * Capability interfaces give many methods a default body (`emptyList()`, `Unit`, `false`) so test
 * fakes stay small. The production adapter must never inherit one of them: a mutation that silently
 * does nothing, or a list that is silently empty, would look like success in the UI.
 */
class EngineContractCoverageTest {
    private val moduleDir: File = generateSequence(File("").absoluteFile) { it.parentFile }
        .map { if (File(it, "src/commonMain").isDirectory) it else File(it, "kotlin/ledgera-ui") }
        .first { File(it, "src/commonMain").isDirectory }

    private val contractSource = File(moduleDir, "src/commonMain/kotlin/app/ledgera/bridge/EngineAdapter.kt").readText()
    private val adapterSource = File(moduleDir, "src/desktopMain/kotlin/app/ledgera/bridge/RustEngineAdapter.kt").readText()

    @Test
    fun `rust adapter overrides every capability method`() {
        val declared = Regex("""suspend fun (\w+)\(""").findAll(contractSource).map { it.groupValues[1] }.toSet()
        val implemented = Regex("""override suspend fun (\w+)\(""").findAll(adapterSource).map { it.groupValues[1] }.toSet()

        assertTrue(declared.isNotEmpty(), "No capability methods found in EngineAdapter.kt")
        val missing = declared - implemented
        assertTrue(missing.isEmpty(), "RustEngineAdapter inherits default capability bodies for: ${missing.sorted()}")
    }
}
