import com.android.build.api.variant.ApplicationAndroidComponentsExtension

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.compose)
    alias(libs.plugins.compose.compiler)
}

/** Processor name of Android to the Rust target. */
val rustTargets = mapOf("arm64-v8a" to "aarch64-linux-android", "x86_64" to "x86_64-linux-android")

// Phones are arm64; x86_64 is for the emulator: -Pledgera.abis=arm64-v8a,x86_64
val abis = providers.gradleProperty("ledgera.abis").orElse("arm64-v8a").get().split(',').map(String::trim)
val androidMinSdk = libs.versions.android.minSdk.get().toInt()

/**
 * The key of released builds, from the environment or `~/.gradle/gradle.properties` and never from the
 * repository. Without it a release is built unsigned.
 */
fun releaseKey(name: String) = providers.gradleProperty("ledgera.android.$name")
    .orElse(providers.environmentVariable("LEDGERA_ANDROID_${name.uppercase()}")).orNull?.takeIf(String::isNotBlank)

val releaseKeystore = releaseKey("keystore")

android {
    namespace = "app.ledgera.android"
    compileSdk = libs.versions.android.compileSdk.get().toInt()
    ndkVersion = libs.versions.android.ndk.get()
    defaultConfig {
        applicationId = "app.ledgera"
        minSdk = androidMinSdk
        targetSdk = libs.versions.android.compileSdk.get().toInt()
        // The Android client has versions of its own, apart from the desktop 3.x. The code only ever grows.
        versionCode = 28
        versionName = "0.1.27"
        ndk { abiFilters += abis }
        // As on the desktop: the cloud sync server this build offers; empty (the beta) asks for one.
        val relayServer = providers.gradleProperty("ledgera.relayServer").orElse("").get()
        buildConfigField("String", "RELAY_SERVER", "\"$relayServer\"")
    }
    buildFeatures { buildConfig = true }
    signingConfigs {
        if (releaseKeystore != null) create("release") {
            storeFile = file(releaseKeystore)
            storePassword = releaseKey("password")
            keyAlias = releaseKey("alias") ?: "ledgera"
            // PKCS12, what keytool makes, has one password for the file and the key.
            keyPassword = storePassword
        }
    }
    buildTypes {
        // Installs next to a released build and keeps its own ledger.
        debug { applicationIdSuffix = ".debug" }
        release { signingConfig = signingConfigs.findByName("release") }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }
}

dependencies {
    implementation(project(":shared"))
    implementation(libs.compose.foundation)
    implementation(libs.kotlinx.coroutines.android)
    implementation(libs.androidx.activity.compose)
}

val rustWorkspace = rootProject.file("../../rust/ledgera_engine")
val rustInputs = fileTree(rustWorkspace) {
    include("Cargo.lock", "**/Cargo.toml", "**/build.rs", "**/src/**", "**/assets/**", "**/keys/**")
    exclude("target/**")
}

/** Builds the engine for each processor with the NDK and lays the libraries out as the APK needs them. */
abstract class BuildAndroidEngine : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE) abstract val sources: ConfigurableFileCollection
    @get:Input abstract val targets: MapProperty<String, String>
    @get:Input abstract val minSdk: Property<Int>
    @get:Internal abstract val workspace: DirectoryProperty
    @get:Internal abstract val ndk: DirectoryProperty
    @get:OutputDirectory abstract val libraries: DirectoryProperty
    @get:Inject abstract val exec: ExecOperations
    @get:Inject abstract val files: FileSystemOperations

    @TaskAction
    fun build() {
        val os = System.getProperty("os.name").lowercase()
        val windows = os.contains("win")
        val host = if (windows) "windows-x86_64" else if (os.contains("mac")) "darwin-x86_64" else "linux-x86_64"
        val tools = ndk.get().dir("toolchains/llvm/prebuilt/$host/bin").asFile
        if (!tools.isDirectory) throw GradleException("The Android NDK is not in ${ndk.get().asFile}")
        val script = if (windows) ".cmd" else ""
        val program = if (windows) ".exe" else ""
        targets.get().forEach { (abi, target) ->
            val compiler = tools.resolve("$target${minSdk.get()}-clang$script").path
            val name = target.replace('-', '_')
            exec.exec {
                workingDir = workspace.get().asFile
                // OpenSSL looks for the compiler of the NDK in PATH.
                environment("PATH", tools.path + File.pathSeparator + System.getenv("PATH"))
                environment("ANDROID_NDK_ROOT", ndk.get().asFile.path)
                environment("CC_$name", compiler)
                environment("AR_$name", tools.resolve("llvm-ar$program").path)
                environment("RANLIB_$name", tools.resolve("llvm-ranlib$program").path)
                environment("CARGO_TARGET_${name.uppercase()}_LINKER", compiler)
                commandLine(
                    "cargo", "build", "--release", "--lib", "-p", "ledgera_engine_kotlin_ffi",
                    "--features", "typst-pdf", "--target", target,
                    // Not where CARGO_TARGET_DIR says: the libraries are taken from here below.
                    "--target-dir", workspace.dir("target").get().asFile.path,
                )
            }
        }
        files.sync {
            targets.get().forEach { (abi, target) ->
                from(workspace.file("target/$target/release/libledgera_engine.so")) { into(abi) }
            }
            into(libraries)
        }
    }
}

val buildAndroidEngine = tasks.register<BuildAndroidEngine>("buildAndroidEngine") {
    sources.from(rustInputs)
    targets.set(abis.associateWith { rustTargets[it] ?: throw GradleException("Unknown processor: $it") })
    minSdk.set(androidMinSdk)
    workspace.set(rustWorkspace)
    libraries.set(layout.buildDirectory.dir("rustLibraries"))
}

extensions.configure<ApplicationAndroidComponentsExtension> {
    buildAndroidEngine.configure { ndk.set(sdkComponents.ndkDirectory) }
    onVariants { variant ->
        variant.sources.jniLibs?.addGeneratedSourceDirectory(buildAndroidEngine, BuildAndroidEngine::libraries)
    }
}
