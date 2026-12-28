import org.gradle.api.tasks.Copy
import org.gradle.api.tasks.JavaExec
import org.gradle.api.tasks.testing.Test
import org.gradle.process.ExecOperations
import org.jetbrains.compose.desktop.application.dsl.TargetFormat
import org.jetbrains.compose.desktop.application.tasks.AbstractJLinkTask
import org.jetbrains.compose.desktop.application.tasks.AbstractJPackageTask
import org.jetbrains.kotlin.gradle.tasks.KotlinCompile
import java.io.ByteArrayOutputStream
import java.util.UUID
import javax.inject.Inject

plugins {
    alias(libs.plugins.kotlin.multiplatform)
    alias(libs.plugins.compose)
    alias(libs.plugins.compose.compiler)
}

kotlin {
    jvmToolchain(21)
    jvm("desktop")

    sourceSets {
        getByName("commonMain") {
            dependencies {
                implementation(libs.compose.runtime)
                implementation(libs.compose.foundation)
                implementation(libs.compose.animation)
                implementation(libs.compose.material3)
                implementation(libs.compose.components.resources)
                implementation(libs.kotlinx.coroutines.core)
            }
        }
        getByName("commonTest") {
            dependencies {
                implementation(kotlin("test"))
            }
        }
        getByName("desktopTest") {
            dependencies {
                implementation(kotlin("test-junit5"))
            }
        }
        getByName("desktopMain") {
            kotlin.srcDir(layout.buildDirectory.dir("generated/uniffi/kotlin"))
            dependencies {
                implementation(compose.desktop.currentOs)
                implementation(libs.kotlinx.coroutines.swing)
                implementation(libs.jna)
                implementation(libs.jna.platform)
            }
        }
    }
}

val rustManifest = rootProject.layout.projectDirectory.file("rust/ledgera_engine/Cargo.toml")
val rustLibraryDir = rootProject.layout.projectDirectory.dir("rust/ledgera_engine/target/release")
val rustWorkspaceDir = rootProject.layout.projectDirectory.dir("rust/ledgera_engine")
val rustInputs = rootProject.fileTree(rustWorkspaceDir) {
    include("Cargo.lock")
    include("Cargo.toml")
    include("**/Cargo.toml")
    include("**/build.rs")
    include("**/src/**")
    include("**/uniffi.toml")
    include("**/keys/**")
    exclude("target/**")
}
val hostOs = System.getProperty("os.name").lowercase()
val nativeLibraryName = when {
    hostOs.contains("win") -> "ledgera_engine.dll"
    hostOs.contains("mac") -> "libledgera_engine.dylib"
    else -> "libledgera_engine.so"
}
val uniffiBindgenName = if (hostOs.contains("win")) {
    "uniffi-bindgen.exe"
} else {
    "uniffi-bindgen"
}
val uniffiOutDir = layout.buildDirectory.dir("generated/uniffi/kotlin")
val uniffiConfig = rootProject.layout.projectDirectory.file("rust/ledgera_engine/kotlin_ffi/uniffi.toml")
val skikoDataDir = rootProject.layout.projectDirectory.dir(".gradle/skiko")

val buildRustKotlinFfi = tasks.register<Exec>("buildRustKotlinFfi") {
    workingDir = rootProject.layout.projectDirectory.asFile
    inputs.files(rustInputs)
    // Compiled into test installers only (tools/updater/try-update.ps1).
    inputs.property("updateTestKey", providers.environmentVariable("LEDGERA_UPDATE_TEST_KEY").orElse(""))
    outputs.files(
        rustLibraryDir.file(nativeLibraryName),
        rustLibraryDir.file(uniffiBindgenName),
    )
    commandLine(
        "cargo",
        "build",
        "--release",
        "--manifest-path",
        rustManifest.asFile.absolutePath,
        "-p",
        "ledgera_engine_kotlin_ffi",
        "--features",
        "typst-pdf",
    )
}

// The helper runs from a copy outside the program folder. On Windows the C runtime bundled with the
// JRE is not found there, so it brings its own. Other flags than the engine: its own target folder.
val updateHelperTargetDir = rootProject.layout.projectDirectory.dir("rust/ledgera_engine/target/update-helper")
val updateHelperName = if (hostOs.contains("win")) "ledgera-update-helper.exe" else "ledgera-update-helper"
val buildUpdateHelper = tasks.register<Exec>("buildUpdateHelper") {
    workingDir = rootProject.layout.projectDirectory.asFile
    inputs.files(rustInputs)
    // On Linux the helper checks the signature of a package as root.
    inputs.property("updateTestKey", providers.environmentVariable("LEDGERA_UPDATE_TEST_KEY").orElse(""))
    outputs.file(updateHelperTargetDir.file("release/$updateHelperName"))
    if (hostOs.contains("win")) environment("RUSTFLAGS", "-C target-feature=+crt-static")
    commandLine(
        "cargo",
        "build",
        "--release",
        "--manifest-path",
        rustManifest.asFile.absolutePath,
        "-p",
        "ledgera_engine_updater",
        "--bin",
        "ledgera-update-helper",
        "--target-dir",
        updateHelperTargetDir.asFile.absolutePath,
    )
}

/** Files next to the installed program: the splash image and the update helper. */
val stageAppResources = tasks.register<Sync>("stageAppResources") {
    from(layout.projectDirectory.dir("appResources"))
    into(layout.buildDirectory.dir("appResources"))
    // In-app updates work with the .msi and the .deb only.
    val platform = when {
        hostOs.contains("win") -> "windows-x64"
        hostOs.contains("linux") -> "linux-x64"
        else -> null
    }
    if (platform != null) {
        dependsOn(buildUpdateHelper)
        from(updateHelperTargetDir.file("release/$updateHelperName")) { into(platform) }
    }
}

tasks.matching { it.name == "prepareAppResources" }.configureEach { dependsOn(stageAppResources) }

val generateUniffiKotlin = tasks.register<Exec>("generateUniffiKotlin") {
    dependsOn(buildRustKotlinFfi)
    // Library mode runs `cargo metadata`, so it must start inside the Cargo workspace.
    workingDir = rustWorkspaceDir.asFile
    // The interface is declared with UniFFI proc-macros in kotlin_ffi, so the
    // bindings are generated from the built library (library mode).
    inputs.files(rustLibraryDir.file(nativeLibraryName), uniffiConfig)
    outputs.dir(uniffiOutDir)
    commandLine(
        rustLibraryDir.file(uniffiBindgenName).asFile.absolutePath,
        "generate",
        "--library",
        rustLibraryDir.file(nativeLibraryName).asFile.absolutePath,
        "--language",
        "kotlin",
        "--out-dir",
        uniffiOutDir.get().asFile.absolutePath,
        "--config",
        uniffiConfig.asFile.absolutePath,
    )
    // The UniFFI template emits code the Kotlin compiler flags (for example
    // `len.toLong()` on a Long). The file is regenerated on every build, so
    // silence those diagnostics in the generated file instead of editing it.
    val generatedDir = uniffiOutDir.map { it.asFile }
    doLast {
        val suppressed = listOf("NAME_SHADOWING", "REDUNDANT_CALL_OF_CONVERSION_METHOD")
        val annotation = suppressed.joinToString(prefix = "@file:Suppress(", postfix = ")") { "\"$it\"" }
        generatedDir.get().walkTopDown().filter { it.isFile && it.extension == "kt" }.forEach { file ->
            val text = file.readText(Charsets.UTF_8)
            val existing = Regex("""^@file:Suppress\([^)]*\)[ \t]*$""", RegexOption.MULTILINE)
            val patched = if (existing.containsMatchIn(text)) {
                existing.replaceFirst(text, annotation)
            } else {
                Regex("""^package\s""", RegexOption.MULTILINE).replaceFirst(text, "$annotation\n\npackage ")
            }
            if (patched != text) file.writeText(patched, Charsets.UTF_8)
        }
    }
}

tasks.withType<KotlinCompile>().configureEach {
    dependsOn(generateUniffiKotlin)
}

tasks.withType<Test>().configureEach {
    useJUnitPlatform()
}

tasks.named<Test>("desktopTest") {
    val testCompilation = kotlin.targets["desktop"].compilations["test"]
    val desktopMainClasses = layout.buildDirectory.dir("classes/kotlin/desktop/main").get().asFile
    // Main resources (window icons) so tests can read what the app loads from its classpath.
    val desktopMainResources = layout.buildDirectory.dir("processedResources/desktop/main").get().asFile
    val testOutputs = testCompilation.output.allOutputs
    val desktopTestClasses = testCompilation.output.classesDirs
    testClassesDirs = desktopTestClasses
    dependsOn("desktopProcessResources")
    classpath = files(desktopMainClasses, desktopMainResources) + testOutputs + (testCompilation.runtimeDependencyFiles ?: files())
    include("**/*Test.class")
}

val localizationDirectory = layout.projectDirectory.dir("src/commonMain/composeResources/files/i18n")
val localizationFiles = listOf("en.tsv", "ru.tsv", "kk.tsv").map { localizationDirectory.file(it).asFile }
val verifyLocalizationCatalogs = tasks.register("verifyLocalizationCatalogs") {
    group = "verification"
    description = "Verify that English, Russian, and Kazakh UI catalogs contain the same keys."
    inputs.files(localizationFiles)
    doLast {
        fun readCatalog(file: java.io.File): Map<String, String> {
            val values = linkedMapOf<String, String>()
            file.readLines(Charsets.UTF_8).forEachIndexed { index, line ->
                if (line.isBlank() || line.startsWith("#")) return@forEachIndexed
                val separator = line.indexOf('\t')
                if (separator <= 0) {
                    throw GradleException("${file.name}:${index + 1}: expected source and translation separated by a tab")
                }
                val key = line.substring(0, separator)
                if (values.putIfAbsent(key, line.substring(separator + 1)) != null) {
                    throw GradleException("${file.name}:${index + 1}: duplicate localization key '$key'")
                }
            }
            return values
        }

        val english = readCatalog(localizationFiles[0])
        val russian = readCatalog(localizationFiles[1])
        val kazakh = readCatalog(localizationFiles[2])
        val missingRussian = english.keys - russian.keys
        val unknownRussian = russian.keys - english.keys
        val missingKazakh = english.keys - kazakh.keys
        val unknownKazakh = kazakh.keys - english.keys
        if (missingRussian.isNotEmpty() || unknownRussian.isNotEmpty() ||
            missingKazakh.isNotEmpty() || unknownKazakh.isNotEmpty()
        ) {
            throw GradleException(
                "Localization catalogs differ: missing RU=${missingRussian.size}, unknown RU=${unknownRussian.size}, " +
                    "missing KK=${missingKazakh.size}, unknown KK=${unknownKazakh.size}",
            )
        }
    }
}

tasks.named("check") {
    dependsOn(verifyLocalizationCatalogs)
}

tasks.matching { it.name in setOf("desktopJar", "packageMsi", "packageExe", "packageDeb", "packageDmg") }.configureEach {
    dependsOn(verifyLocalizationCatalogs)
}

tasks.register<JavaExec>("traceHotkeys") {
    group = "verification"
    description = "Validate the shortcut registry and write a hotkey trace report."
    dependsOn("compileTestKotlinDesktop")
    val testCompilation = kotlin.targets["desktop"].compilations["test"]
    val reportFile = layout.buildDirectory.file("reports/hotkeys/registry-trace.txt")
    mainClass.set("app.ledgera.shortcuts.ShortcutTraceMainKt")
    systemProperty("ledgera.hotkeys.trace.report", reportFile.get().asFile.absolutePath)
    classpath = files(
        layout.buildDirectory.dir("classes/kotlin/desktop/test"),
        layout.buildDirectory.dir("classes/kotlin/desktop/main"),
        layout.buildDirectory.dir("processedResources/desktop/test"),
        layout.buildDirectory.dir("processedResources/desktop/main"),
    ) + (testCompilation.runtimeDependencyFiles ?: files())
}

tasks.register<JavaExec>("soakHotkeys") {
    group = "verification"
    description = "Run a long-lived shortcut dispatcher stability soak."
    dependsOn("compileTestKotlinDesktop")
    val testCompilation = kotlin.targets["desktop"].compilations["test"]
    val reportFile = layout.buildDirectory.file("reports/hotkeys/soak.txt")
    mainClass.set("app.ledgera.shortcuts.ShortcutSoakMainKt")
    systemProperty(
        "ledgera.hotkeys.soak.seconds",
        providers.gradleProperty("ledgera.hotkeys.soak.seconds").orElse("3600").get(),
    )
    systemProperty("ledgera.hotkeys.soak.report", reportFile.get().asFile.absolutePath)
    classpath = files(
        layout.buildDirectory.dir("classes/kotlin/desktop/test"),
        layout.buildDirectory.dir("classes/kotlin/desktop/main"),
        layout.buildDirectory.dir("processedResources/desktop/test"),
        layout.buildDirectory.dir("processedResources/desktop/main"),
    ) + (testCompilation.runtimeDependencyFiles ?: files())
}

tasks.named("desktopProcessResources", Copy::class) {
    dependsOn(buildRustKotlinFfi)
    from(rustLibraryDir) {
        include("ledgera_engine.dll", "libledgera_engine.so", "libledgera_engine.dylib")
        into("native")
    }
}

tasks.withType<JavaExec>().configureEach {
    jvmArgs("-Dskiko.data.path=${skikoDataDir.asFile.absolutePath}")
    // GRADLE_OPTS -D values belong to the Gradle JVM, not to forked JavaExec
    // processes, so forward the trace settings explicitly as project properties.
    listOf("ledgera.trace.hotkeys", "ledgera.trace.hotkeys.file", "ledgera.profile", "ledgera.relay.server").forEach { key ->
        providers.gradleProperty(key).orNull?.takeIf { it.isNotBlank() }?.let { value ->
            systemProperty(key, value)
        }
    }
}

compose.resources {
    packageOfResClass = "app.ledgera.resources"
}

// The JVM shows this image the moment the process starts, before Compose and the window are up,
// and closes it when the first window appears. Installed builds read it from the app's resources
// directory; desktopRun gets the project copy below.
val splashImage = layout.projectDirectory.file("appResources/common/splash.png")

// Shown to people; updates compare the third number of packageVersion.
val appVersion = providers.gradleProperty("ledgera.version").orElse("3.0.0-beta.1").get()

compose.desktop {
    application {
        mainClass = "app.ledgera.MainKt"
        jvmArgs += listOf(
            "-splash:\$APPDIR/resources/splash.png",
            "-Dledgera.version=$appVersion",
        )
        // The cloud sync server this build offers by default; empty (the beta) asks for one.
        providers.gradleProperty("ledgera.relayServer").orNull?.takeIf { it.isNotBlank() }?.let { server ->
            jvmArgs += "-Dledgera.relay.server=$server"
        }
        nativeDistributions {
            appResourcesRootDir.set(layout.buildDirectory.dir("appResources"))
            targetFormats(TargetFormat.Dmg, TargetFormat.Msi, TargetFormat.Exe, TargetFormat.Deb)
            // A name of its own, so the beta installs next to the Tkinter build instead of over it.
            packageName = "LedgeraBeta"
            // MSI needs MAJOR.MINOR.BUILD; CI passes the run number as BUILD so every test
            // installer upgrades the previous one in place.
            packageVersion = providers.gradleProperty("ledgera.packageVersion").orElse("3.0.0").get()
            description = "Ledgera personal finance (v3 beta)"
            vendor = "Ledgera"
            // The jlink runtime holds only these modules (checked with suggestRuntimeModules);
            // jdk.unsupported is for JNA and Skiko. jdk.localedata names the countries in Russian and
            // Kazakh; suggestRuntimeModules does not see it, and without it they silently turn English.
            modules("java.desktop", "java.instrument", "java.prefs", "jdk.unsupported", "jdk.localedata")
            val icons = layout.projectDirectory.dir("packaging/icons")
            windows {
                iconFile.set(icons.file("ledgera.ico"))
                menuGroup = "Ledgera"
                shortcut = true
                menu = true
                // Per-user install: no administrator rights needed on the test machine.
                perUserInstall = true
                dirChooser = true
                upgradeUuid = "6f0c8f1e-3b8a-4d4e-9a57-1c2f5b7d9e31"
            }
            linux {
                iconFile.set(icons.file("ledgera.png"))
                packageName = "ledgera-beta"
                menuGroup = "Office;Finance"
                shortcut = true
            }
        }
    }
}

// The sync key and API keys live in the desktop's keyring through secret-tool, which Ubuntu does not
// install by default; without it they are lost when the app closes. apt brings it with the package.
tasks.withType<AbstractJPackageTask>().matching { it.name == "packageDeb" }.configureEach {
    freeArgs.addAll("--linux-package-deps", "libsecret-tools")

    // Compose copies the app resources without their permissions, but an update starts the helper of the
    // installed program as root (docs/updater.md), so inside the package it has to be executable.
    // The package also gets its card for software centres (packaging/linux/README.md).
    val execSupport = objects.newInstance<ExecSupport>()
    val packages = destinationDir
    val unpacked = layout.buildDirectory.dir("tmp/deb-contents")
    val helperName = updateHelperName
    val softwareCard = layout.projectDirectory.file("packaging/linux/software_card.py").asFile
    val shownVersion = appVersion
    inputs.dir(layout.projectDirectory.dir("packaging/linux"))
    inputs.dir(rootProject.layout.projectDirectory.dir("docs/releases"))
    doLast {
        val deb = packages.get().asFile.listFiles().orEmpty().single { it.extension == "deb" }
        val folder = unpacked.get().asFile
        folder.deleteRecursively()
        folder.parentFile.mkdirs()
        execSupport.exec.exec { commandLine("dpkg-deb", "--raw-extract", deb.path, folder.path) }
        val helper = folder.walk().single { it.isFile && it.name == helperName }
        check(helper.setExecutable(true, false)) { "The update helper could not be made executable" }
        execSupport.exec.exec { commandLine("python3", softwareCard.path, folder.path, shownVersion) }
        execSupport.exec.exec { commandLine("dpkg-deb", "--root-owner-group", "--build", folder.path, deb.path) }
        folder.deleteRecursively()
    }
}

// Packages for the other Linux systems, made from the finished .deb so that all of them hold the same
// files (packaging/linux/README.md). Not Compose's own packageRpm: it would lack the card.
fun registerFromDeb(name: String, folder: String, fileName: String, runtime: Provider<String>? = null) =
    tasks.register<Exec>(name) {
        val debs = layout.buildDirectory.dir("compose/binaries/main/deb")
        val script = layout.projectDirectory.file("packaging/linux/other_packages.py")
        val target = layout.buildDirectory.file("compose/binaries/main/$folder/$fileName")
        dependsOn("packageDeb")
        inputs.dir(debs)
        inputs.files(script, layout.projectDirectory.file("packaging/linux/ledgera.spec"))
        inputs.property("runtime", runtime?.orElse("") ?: "")
        outputs.file(target)
        executable = "python3"
        argumentProviders.add {
            val deb = debs.get().asFile.listFiles().orEmpty().single { it.extension == "deb" }
            val runtimeFile = runtime?.let {
                it.orNull ?: throw GradleException("$name needs -Pledgera.appImageRuntime=<AppImage runtime>")
            }
            listOfNotNull(script.asFile.path, deb.path, target.get().asFile.path, runtimeFile)
        }
    }

val linuxPackageVersion = providers.gradleProperty("ledgera.packageVersion").orElse("3.0.0").get()
registerFromDeb("rpmFromDeb", "rpm", "ledgera-beta-$linuxPackageVersion-1.x86_64.rpm")
registerFromDeb(
    "appImageFromDeb",
    "appimage",
    "Ledgera-beta-$linuxPackageVersion-x86_64.AppImage",
    providers.gradleProperty("ledgera.appImageRuntime"),
)

interface ExecSupport {
    @get:Inject
    val exec: ExecOperations
}

// Class-data sharing (CDS): the JVM maps parsed classes from archives instead of reading them from the
// jars, which takes about 1.3 s off the start of an installed build. It needs two archives: the base
// one for the JDK classes, written here, and one for the app's classes (see below).
//
// jlink's own --generate-cds-archive needs bin/java, which Compose strips from the runtime image. Put
// the launcher back for a moment, let it write the base archive for exactly this image, check that the
// JVM accepts it, and take the launcher away again.
tasks.withType<AbstractJLinkTask>().configureEach {
    val execSupport = objects.newInstance<ExecSupport>()
    val launcherName = if (hostOs.contains("win")) "java.exe" else "java"
    val jdkHome = javaHome
    val runtimeImage = destinationDir
    // Only the interface languages: the data of every other locale would add about 10 MB.
    freeArgs.add("--include-locales=en,ru,kk")
    doLast {
        val launcher = runtimeImage.get().file("bin/$launcherName").asFile
        File(jdkHome.get(), "bin/$launcherName").copyTo(launcher, overwrite = true)
        launcher.setExecutable(true)
        try {
            listOf(listOf("-Xshare:dump"), listOf("-Xshare:on", "-version")).forEach { arguments ->
                val output = ByteArrayOutputStream()
                val result = execSupport.exec.exec {
                    commandLine(listOf(launcher.absolutePath) + arguments)
                    standardOutput = output
                    errorOutput = output
                    isIgnoreExitValue = true
                }
                if (result.exitValue != 0) {
                    throw GradleException("java ${arguments.joinToString(" ")} failed in the runtime image:\n$output")
                }
            }
        } finally {
            launcher.delete()
        }
        // ClassArchives records the app's archive with it: the app's own launcher would show the splash.
        if (hostOs.contains("win")) {
            File(jdkHome.get(), "bin/javaw.exe").copyTo(runtimeImage.get().file("bin/javaw.exe").asFile, overwrite = true)
        }
        // JDK 21 writes the archive read-only, and a rebuild could not replace it on Windows.
        runtimeImage.get().asFile.walk().filter { it.extension == "jsa" }.forEach { it.setWritable(true) }
    }
}

// The archive of the app's classes, written on the user's machine because the JVM checks it against the
// installed jars. ClassArchives records it in a background process after the first start: a JVM that
// records starts three times slower. The JVM never replaces an archive that no longer matches the jars,
// so every set of jars gets its own file name. Windows only: there the per-user install directory is
// writable, while /opt is not and a macOS bundle would lose its signature.
if (hostOs.contains("win")) {
    val nameClassArchive = tasks.register("nameClassArchive") {
        val nameFile = layout.buildDirectory.file("cds/archive-name.txt")
        inputs.files(tasks.named("desktopJar"), configurations.named("desktopRuntimeClasspath"))
        inputs.property("version", compose.desktop.application.nativeDistributions.packageVersion)
        outputs.file(nameFile)
        // Random, not a hash of the jars: the JVM also compares their timestamps.
        doLast { nameFile.get().asFile.writeText("ledgera-${UUID.randomUUID().toString().take(8)}.jsa") }
    }
    val archiveArgs = nameClassArchive.map { task ->
        val archive = "\$APPDIR/${task.outputs.files.singleFile.readText()}"
        listOf("-XX:SharedArchiveFile=$archive", "-Dledgera.classArchive=$archive")
    }
    // Compose sets launcherJvmArgs after this script has run, so add to it later still.
    gradle.projectsEvaluated {
        tasks.withType<AbstractJPackageTask>().configureEach {
            dependsOn(nameClassArchive)
            launcherJvmArgs.addAll(archiveArgs)
        }
    }
}

// Kotlin Multiplatform registers desktopRun from its JVM target after the
// project has been evaluated, and its registration action overwrites an entry
// point set inside configureEach. Set it once the task exists, during the
// configuration phase; mutating task properties from doFirst is deprecated and
// fails with Gradle 10.
gradle.projectsEvaluated {
    tasks.named<JavaExec>("desktopRun") {
        mainClass.set("app.ledgera.MainKt")
        // $APPDIR only exists in an installed build; point the splash at the project copy instead.
        jvmArgs = jvmArgs.orEmpty().filterNot { it.startsWith("-splash:") } +
            "-splash:${splashImage.asFile.absolutePath}"
    }
}
