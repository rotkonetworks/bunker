import com.android.build.api.variant.impl.VariantOutputImpl
import java.util.Properties
import javax.inject.Inject
import org.gradle.process.ExecOperations

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

// The one place the app version is set. versionCode follows from it:
// major * 1_000_000 + minor * 1_000 + patch.
val appVersionName = "0.2.1"

fun versionCodeOf(name: String): Int {
    val parts = name.split(".").map { it.toInt() }
    require(parts.size == 3) { "versionName must be major.minor.patch, got $name" }
    val (major, minor, patch) = parts
    require(minor < 1_000 && patch < 1_000) { "minor and patch must be below 1000" }
    return major * 1_000_000 + minor * 1_000 + patch
}

val ndkVersionPinned = "28.2.13676358"
val minSdkLevel = 26
val rustAbis = listOf("arm64-v8a", "armeabi-v7a", "x86_64")

// ---------------------------------------------------------------------------
// Rust core (rust/core): cargo-ndk cross-builds libbunker_core.so per ABI,
// and the crate's own uniffi-bindgen bin writes the Kotlin bindings.
// Both land under android/build/generated and are wired into every variant.
// ---------------------------------------------------------------------------

val rustDir: File = rootDir.resolve("rust")
val cargo: String = File(System.getProperty("user.home"), ".cargo/bin/cargo")
    .takeIf { it.canExecute() }?.absolutePath ?: "cargo"

/** Cross-compiles the core library for Android with cargo-ndk. */
abstract class CargoNdkBuild @Inject constructor(private val execOps: ExecOperations) : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val rustSources: ConfigurableFileCollection

    @get:Internal abstract val workspace: DirectoryProperty
    @get:Input abstract val cargoBin: Property<String>
    @get:Input abstract val ndkHome: Property<String>
    @get:Input abstract val abis: ListProperty<String>
    @get:Input abstract val apiLevel: Property<Int>
    @get:Input abstract val release: Property<Boolean>

    @get:OutputDirectory abstract val jniLibsDir: DirectoryProperty

    @TaskAction
    fun build() {
        val out = jniLibsDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()
        val args = mutableListOf(cargoBin.get(), "ndk")
        abis.get().forEach { args += listOf("-t", it) }
        args += listOf("--platform", apiLevel.get().toString(), "-o", out.absolutePath)
        // --locked: build exactly the dependency versions in Cargo.lock.
        args += listOf("build", "-p", "bunker_core", "--lib", "--locked")
        if (release.get()) args += "--release"
        execOps.exec {
            workingDir = workspace.get().asFile
            environment("ANDROID_NDK_HOME", ndkHome.get())
            environment("ANDROID_NDK_ROOT", ndkHome.get())
            commandLine(args)
        }
    }
}

/**
 * Generates Kotlin bindings from a host build of the core. Uses the debug
 * profile on purpose: the workspace release profile strips symbols, and
 * uniffi reads its metadata from them.
 */
abstract class UniffiKotlinBindings @Inject constructor(private val execOps: ExecOperations) : DefaultTask() {
    @get:InputFiles @get:PathSensitive(PathSensitivity.RELATIVE)
    abstract val rustSources: ConfigurableFileCollection

    @get:Internal abstract val workspace: DirectoryProperty
    @get:Input abstract val cargoBin: Property<String>

    @get:OutputDirectory abstract val kotlinDir: DirectoryProperty

    @TaskAction
    fun generate() {
        val out = kotlinDir.get().asFile
        out.deleteRecursively()
        out.mkdirs()
        val ws = workspace.get().asFile
        execOps.exec {
            workingDir = ws
            commandLine(cargoBin.get(), "build", "-p", "bunker_core", "--lib", "--locked")
        }
        val lib = ws.resolve("target/debug/libbunker_core.so")
        execOps.exec {
            workingDir = ws
            commandLine(
                cargoBin.get(), "run", "-p", "bunker_core", "--features", "cli", "--bin", "uniffi-bindgen", "--locked", "--",
                "generate", "--library", lib.absolutePath,
                "--language", "kotlin", "--no-format", "--out-dir", out.absolutePath,
            )
        }
    }
}

val rustInputs = files(
    rustDir.resolve("Cargo.toml"),
    rustDir.resolve("Cargo.lock"),
    fileTree(rustDir) {
        include("*/Cargo.toml", "*/src/**", "*/build.rs", "*/uniffi.toml")
        exclude("target/**")
    },
)

val uniffiBindings = tasks.register<UniffiKotlinBindings>("uniffiBindings") {
    group = "rust"
    description = "Generates Kotlin bindings for bunker_core."
    rustSources.from(rustInputs)
    workspace.set(rustDir)
    cargoBin.set(cargo)
    kotlinDir.set(layout.buildDirectory.dir("generated/uniffi/kotlin"))
}

android {
    namespace = "net.rotko.bunker"
    compileSdk = 37
    ndkVersion = ndkVersionPinned

    defaultConfig {
        applicationId = "net.rotko.bunker"
        minSdk = minSdkLevel
        targetSdk = 36
        versionName = appVersionName
        versionCode = versionCodeOf(appVersionName)
        ndk { abiFilters += rustAbis }
    }

    // Signed only when keystore.properties (gitignored) exists; otherwise the
    // release APK is unsigned and must be signed out of band.
    val keystoreFile = rootProject.file("keystore.properties")
    if (keystoreFile.exists()) {
        val ks = Properties().apply { keystoreFile.inputStream().use { load(it) } }
        signingConfigs {
            create("release") {
                storeFile = rootProject.file(ks.getProperty("storeFile"))
                storePassword = ks.getProperty("storePassword")
                keyAlias = ks.getProperty("keyAlias")
                keyPassword = ks.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            signingConfig = signingConfigs.findByName("release")
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures {
        compose = true
        buildConfig = true
    }

    // Compose UI tests run on the JVM under Robolectric.
    testOptions {
        unitTests.isIncludeAndroidResources = true
        unitTests.all { test ->
            // Screenshot tests (ScreenshotTest) render every main screen on
            // every run, but write PNGs only when asked:
            //   ./gradlew :android:testDebugUnitTest -Proborazzi.record=true
            // PNGs land in android/build/outputs/roborazzi, never in git.
            val record = providers.gradleProperty("roborazzi.record").orNull == "true"
            test.systemProperty("roborazzi.test.record", record.toString())
            test.systemProperty("roborazzi.record.filePathStrategy", "relativePathFromRoborazziContextOutputDirectory")
        }
    }
}

androidComponents {
    val ndkDir = sdkComponents.sdkDirectory.map { it.dir("ndk/$ndkVersionPinned").asFile.absolutePath }
    onVariants { variant ->
        val name = variant.name.replaceFirstChar { it.uppercase() }
        val cargoNdk = tasks.register<CargoNdkBuild>("cargoNdk$name") {
            group = "rust"
            description = "Builds bunker_core for ${variant.name} with cargo-ndk."
            rustSources.from(rustInputs)
            workspace.set(rustDir)
            cargoBin.set(cargo)
            ndkHome.set(ndkDir)
            abis.set(rustAbis)
            apiLevel.set(minSdkLevel)
            release.set(variant.buildType == "release")
            jniLibsDir.set(layout.buildDirectory.dir("generated/rust/${variant.name}/jniLibs"))
        }
        variant.sources.jniLibs?.addGeneratedSourceDirectory(cargoNdk, CargoNdkBuild::jniLibsDir)
        variant.sources.kotlin?.addGeneratedSourceDirectory(uniffiBindings, UniffiKotlinBindings::kotlinDir)
        // APK names: Bunker.apk (release, signed or not) and Bunker-debug.apk.
        // AGP 9 dropped the old applicationVariants API; outputFileName is
        // only reachable through VariantOutputImpl.
        val apkName = if (variant.buildType == "release") "Bunker.apk" else "Bunker-${variant.name}.apk"
        variant.outputs.forEach { (it as? VariantOutputImpl)?.outputFileName?.set(apkName) }
        tasks.matching { it.name == "pre${name}Build" }.configureEach {
            dependsOn(cargoNdk, uniffiBindings)
        }
    }
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.compose.ui)
    implementation(libs.compose.foundation)
    implementation(libs.compose.material3)
    // JNA ships its native dispatch library inside the AAR.
    implementation(libs.jna) { artifact { type = "aar" } }
    // Keystore unlock prompt (Apache-2.0); BiometricPrompt needs a FragmentActivity.
    implementation(libs.androidx.biometric)
    implementation(libs.androidx.fragment)
    // Camera preview and frames for QR scanning (Apache-2.0).
    implementation(libs.camerax.camera2)
    implementation(libs.camerax.lifecycle)
    // PreviewView only. camera-view depends on camera-video for its
    // CameraController video recording, which brings media3 (muxer,
    // container, common) and full Guava; Bunker never records video.
    implementation(libs.camerax.view) {
        exclude(group = "androidx.camera", module = "camera-video")
    }
    // QR encode and decode, pure Java, no Play Services (Apache-2.0).
    implementation(libs.zxing.core)

    testImplementation(libs.junit)
    // Accessibility-tree tests of the secret screens (SecretContentTest).
    testImplementation(libs.robolectric)
    testImplementation(libs.compose.ui.test.junit4)
    // Screenshot tests of every main screen on the JVM (Apache-2.0).
    testImplementation(libs.roborazzi)
    testImplementation(libs.roborazzi.compose)
}
