import com.android.ide.common.vectordrawable.Svg2Vector

// The shared Kotlin UI of kotlin/ledgera-ui and the Rust engine, compiled for Android.
plugins {
    alias(libs.plugins.kotlin.multiplatform)
    alias(libs.plugins.compose)
    alias(libs.plugins.compose.compiler)
    alias(libs.plugins.android.kmp.library)
}

val uiSources = rootProject.file("../ledgera-ui/src")
val rustWorkspace = rootProject.file("../../rust/ledgera_engine")
val bindings = layout.buildDirectory.dir("generated/uniffi/kotlin")

kotlin {
    jvmToolchain(21)
    androidLibrary {
        namespace = "app.ledgera.shared"
        compileSdk = libs.versions.android.compileSdk.get().toInt()
        minSdk = libs.versions.android.minSdk.get().toInt()
        androidResources { enable = true }
        // Run on the computer, without a phone: :shared:testAndroidHostTest
        withHostTest { isIncludeAndroidResources = true }
    }
    sourceSets {
        commonMain {
            kotlin.srcDir(uiSources.resolve("commonMain/kotlin"))
            dependencies {
                implementation(libs.compose.runtime)
                implementation(libs.compose.foundation)
                implementation(libs.compose.animation)
                api(libs.compose.material3)
                implementation(libs.compose.components.resources)
                api(libs.kotlinx.coroutines.core)
            }
        }
        androidMain {
            kotlin.srcDirs(uiSources.resolve("jvmShared/kotlin"), uiSources.resolve("androidMain/kotlin"), bindings)
            dependencies {
                implementation(libs.kotlinx.coroutines.android)
                implementation(libs.androidx.activity.compose)
                implementation("${libs.jna.asProvider().get()}@aar")
            }
        }
        getByName("androidHostTest") {
            kotlin.srcDir(uiSources.resolve("androidHostTest/kotlin"))
            dependencies {
                implementation(kotlin("test-junit"))
                implementation(libs.robolectric)
            }
        }
    }
}

/** Compose draws SVG everywhere but on Android, so the icons become vector drawables under the same names. */
abstract class AndroidComposeResources : DefaultTask() {
    @get:InputDirectory @get:PathSensitive(PathSensitivity.RELATIVE) abstract val source: DirectoryProperty
    @get:OutputDirectory abstract val target: DirectoryProperty

    @TaskAction
    fun convert() {
        val out = target.get().asFile
        out.deleteRecursively()
        source.get().asFile.copyRecursively(out)
        out.walk().filter { it.extension == "svg" }.toList().forEach { svg ->
            val problems = svg.resolveSibling("${svg.nameWithoutExtension}.xml").outputStream().use {
                Svg2Vector.parseSvgToXml(svg.toPath(), it)
            }
            if (!problems.isNullOrBlank()) throw GradleException("${svg.name}: $problems")
            svg.delete()
        }
    }
}

val androidComposeResources = tasks.register<AndroidComposeResources>("androidComposeResources") {
    source.set(uiSources.resolve("commonMain/composeResources"))
    target.set(layout.buildDirectory.dir("androidComposeResources"))
}

compose.resources {
    packageOfResClass = "app.ledgera.resources"
    customDirectory("commonMain", androidComposeResources.flatMap { it.target })
}

// The bindings are the same for every platform, except how they free objects: Android has no
// java.lang.ref.Cleaner before API 33. They are read from the desktop library, built once anyway.
val windowsHost = System.getProperty("os.name").lowercase().contains("win")
val rustInputs = fileTree(rustWorkspace) {
    include("Cargo.lock", "**/Cargo.toml", "**/build.rs", "**/src/**", "**/assets/**", "**/uniffi.toml", "**/keys/**")
    exclude("target/**")
}
val hostRelease = rustWorkspace.resolve("target/release")
val hostLibrary = when {
    windowsHost -> "ledgera_engine.dll"
    System.getProperty("os.name").lowercase().contains("mac") -> "libledgera_engine.dylib"
    else -> "libledgera_engine.so"
}
val bindgen = if (windowsHost) "uniffi-bindgen.exe" else "uniffi-bindgen"

val buildHostEngine = tasks.register<Exec>("buildHostEngine") {
    workingDir = rustWorkspace
    inputs.files(rustInputs)
    outputs.files(hostRelease.resolve(hostLibrary), hostRelease.resolve(bindgen))
    commandLine("cargo", "build", "--release", "-p", "ledgera_engine_kotlin_ffi", "--features", "typst-pdf")
}

val generateUniffiKotlin = tasks.register<Exec>("generateUniffiKotlin") {
    dependsOn(buildHostEngine)
    workingDir = rustWorkspace
    val config = file("uniffi.toml")
    inputs.files(hostRelease.resolve(hostLibrary), config)
    outputs.dir(bindings)
    commandLine(
        hostRelease.resolve(bindgen).path, "generate", "--library", hostRelease.resolve(hostLibrary).path,
        "--language", "kotlin", "--no-format", "--out-dir", bindings.get().asFile.path, "--config", config.path,
    )
}
tasks.matching { it.name.startsWith("compile") }.configureEach { dependsOn(generateUniffiKotlin) }
