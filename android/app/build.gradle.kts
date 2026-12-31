import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

// The version is the workspace's (one version for the desktop and the Android app).
val workspaceVersion: String = Regex("""(?m)^version = "([^"]+)"""")
    .find(file("../../Cargo.toml").readText())!!.groupValues[1]
// The Kotlin half of the certificate check must be the same version as the Rust crate (Cargo.lock says which).
val verifierVersion: String = file("../../Cargo.lock").readLines().let { lines ->
    val at = lines.indexOfFirst { it.trim() == "name = \"rustls-platform-verifier-android\"" }
    lines.drop(at + 1).first { it.trimStart().startsWith("version = ") }.substringAfter('"').substringBefore('"')
}
/** The Android version line, from the script the release workflow uses too. */
fun androidScript(argument: String): String = try {
    val process = ProcessBuilder("scripts/android-version.sh", argument).directory(rootDir.parentFile).redirectErrorStream(true).start()
    process.inputStream.bufferedReader().readText().trim().also { process.waitFor() }
} catch (e: Exception) {
    if (argument == "code") "1100000" else "1.0.0"
}

android {
    namespace = "com.vizamba.app"
    compileSdk = 35

    defaultConfig {
        applicationId = "com.vizamba.app"
        minSdk = 29
        targetSdk = 35
        // The app has its own version line (android/VERSION and scripts/android-version.sh), apart from the desktop's. The release
        // workflow passes -PappVersion and -PappCode; a build on a computer asks the same script.
        versionCode = (project.findProperty("appCode") as String?)?.toInt() ?: androidScript("code").toInt()
        versionName = (project.findProperty("appVersion") as String?) ?: androidScript("")
        ndk { abiFilters += listOf("arm64-v8a", "armeabi-v7a", "x86_64") }
    }

    // The release key comes from the environment (the release workflow's secrets); without it a test build is signed with the debug key.
    val releaseKey = System.getenv("ANDROID_KEYSTORE")?.takeIf { it.isNotBlank() }
    if (releaseKey != null) {
        signingConfigs.create("release") {
            storeFile = file(releaseKey)
            storePassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
            keyAlias = System.getenv("ANDROID_KEY_ALIAS")
            keyPassword = System.getenv("ANDROID_KEYSTORE_PASSWORD")
        }
    }

    buildTypes {
        release {
            // Compose is many times faster optimised than as a debug build: the phone is judged by this one.
            isMinifyEnabled = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
            // Until there is a real release key, test builds are signed with the debug key (so they update the installed debug app).
            signingConfig = signingConfigs.findByName("release") ?: signingConfigs.getByName("debug")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures { compose = true }
    sourceSets["main"].jniLibs.srcDir(layout.buildDirectory.dir("rustJniLibs"))
}

dependencies {
    val composeBom = platform("androidx.compose:compose-bom:2024.10.01")
    implementation(composeBom)
    implementation("androidx.activity:activity-compose:1.9.3")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.media3:media3-session:1.5.1")
    implementation("androidx.media3:media3-common:1.5.1")
    implementation("com.google.guava:guava:33.3.1-android")
    implementation("org.rustls:rustls-platform-verifier:$verifierVersion")
    implementation("io.coil-kt:coil-compose:2.7.0")
    // Reading the QR code the desktop shows (no Google services: the camera through CameraX, the code through ZXing).
    implementation("androidx.camera:camera-core:1.3.4")
    implementation("androidx.camera:camera-camera2:1.3.4")
    implementation("androidx.camera:camera-lifecycle:1.3.4")
    implementation("androidx.camera:camera-view:1.3.4")
    implementation("com.google.zxing:core:3.5.3")
    testImplementation("junit:junit:4.13.2")
    implementation("androidx.security:security-crypto:1.1.0-alpha06")
}

// The Rust library: built for each phone architecture with cargo-ndk before the app is packaged.
val cargoNdk = tasks.register<Exec>("cargoNdk") {
    workingDir = file("../..")
    val out = layout.buildDirectory.dir("rustJniLibs").get().asFile
    val ndk = System.getenv("ANDROID_NDK_HOME") ?: "${System.getenv("ANDROID_HOME")}/ndk/27.2.12479018"
    environment("ANDROID_NDK_HOME", ndk)
    commandLine(
        listOf("cargo", "ndk", "--platform", "29", "-t", "arm64-v8a", "-t", "armeabi-v7a", "-t", "x86_64", "-o", out.absolutePath, "build", "-p", "vizamba-android", "--release"),
    )
}
tasks.matching { it.name == "preBuild" }.configureEach { dependsOn(cargoNdk) }
