import java.util.Properties


plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

val minSdkVersion = 26
val abis = listOf("arm64-v8a", "armeabi-v7a", "x86_64")
val coreDir = rootProject.layout.projectDirectory.dir("../core")
val jniLibsDir = layout.projectDirectory.dir("src/main/jniLibs")
val bindingsDir = layout.buildDirectory.dir("generated/uniffi")
val noticesDir = layout.buildDirectory.dir("generated/notices")
// Android Studio launched from the Dock does not inherit the shell PATH.
val cargo = File(System.getProperty("user.home"), ".cargo/bin/cargo").takeIf { it.exists() }?.path ?: "cargo"

android {
    namespace = "io.github.mohamadadithya.holypdf"
    compileSdk {
        version = release(37) { minorApiLevel = 1 }
    }
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "io.github.mohamadadithya.holypdf"
        minSdk = minSdkVersion
        targetSdk = 37
        versionCode = 1
        versionName = "0.1.0"
        // Only ship ABIs the Rust core is built for; JNA alone brings more.
        ndk { abiFilters += abis }
    }

    // keystore.properties (never committed) holds the upload key: storeFile, storePassword, keyAlias, keyPassword.
    val keystoreFile = rootProject.file("keystore.properties")
    signingConfigs {
        if (keystoreFile.exists()) {
            create("upload") {
                val keystore = Properties().apply { keystoreFile.inputStream().use { load(it) } }
                storeFile = rootProject.file(keystore.getProperty("storeFile"))
                storePassword = keystore.getProperty("storePassword")
                keyAlias = keystore.getProperty("keyAlias")
                keyPassword = keystore.getProperty("keyPassword")
            }
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Without an upload key the release build is signed with the debug key, so it can be installed for testing. Google Play refuses it.
            signingConfig = signingConfigs.findByName("upload") ?: signingConfigs.getByName("debug")
        }
    }

    buildFeatures {
        compose = true
    }

    packaging {
        // cargo-ndk also copies the cdylib that pdfium-render builds; the core links it statically.
        jniLibs.excludes += "**/libpdfium_render-*.so"
    }

    sourceSets["main"].kotlin.directories.add(bindingsDir.get().asFile.path)
    sourceSets["main"].assets.directories.add(noticesDir.get().asFile.path)
}

val fetchPdfium = tasks.register<Exec>("fetchPdfium") {
    description = "Downloads libpdfium.so for every Android ABI into src/main/jniLibs."
    commandLine(rootProject.layout.projectDirectory.file("../scripts/fetch-pdfium.sh").asFile.absolutePath, "android")
}

val cargoNdkBuild = tasks.register<Exec>("cargoNdkBuild") {
    description = "Builds the Rust core for every Android ABI into src/main/jniLibs."
    workingDir(coreDir)
    val ndkDirectory = androidComponents.sdkComponents.ndkDirectory
    doFirst { environment("ANDROID_NDK_HOME", ndkDirectory.get().asFile.absolutePath) }
    commandLine(
        cargo, "ndk",
        *abis.flatMap { listOf("-t", it) }.toTypedArray(),
        "-P", minSdkVersion.toString(),
        "-o", jniLibsDir.asFile.absolutePath,
        "build", "--release",
    )
}

val cargoHostBuild = tasks.register<Exec>("cargoHostBuild") {
    description = "Builds the Rust core for this machine, which uniffiBindgen reads the API from."
    workingDir(coreDir)
    commandLine(cargo, "build", "-p", "holypdf-core")
}

val uniffiBindgen = tasks.register<Exec>("uniffiBindgen") {
    description = "Generates Kotlin bindings from a host build of the Rust core."
    dependsOn(cargoHostBuild)
    // Release Android libraries are stripped, which removes the UniFFI metadata, so read it from a host build.
    // shortcut: host library path assumes macOS or Linux, add the Windows .dll name if someone builds there.
    val hostLibrary = if (System.getProperty("os.name").startsWith("Mac")) "libholypdf_core.dylib" else "libholypdf_core.so"
    workingDir(coreDir)
    commandLine(
        cargo, "run", "-p", "holypdf-core", "--features", "cli", "--bin", "uniffi-bindgen", "--",
        "generate", "--library", "target/debug/$hostLibrary",
        "--language", "kotlin", "--no-format",
        "--out-dir", bindingsDir.get().asFile.absolutePath,
    )
}

val thirdPartyNotices = tasks.register<Exec>("thirdPartyNotices") {
    description = "Collects the licenses of PDFium, the Rust crates and the Android libraries for the About screen."
    dependsOn(fetchPdfium, cargoNdkBuild)
    commandLine(
        "python3",
        rootProject.layout.projectDirectory.file("../scripts/third-party-notices.py").asFile.absolutePath,
        noticesDir.get().file("third_party_licenses.json").asFile.absolutePath,
    )
}

tasks.named("preBuild") {
    dependsOn(fetchPdfium, cargoNdkBuild, uniffiBindgen, thirdPartyNotices)
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.jna) { artifact { type = "aar" } }
    testImplementation(libs.junit)
}
