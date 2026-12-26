import java.util.Properties

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

// The signing key is not part of the source. Without key.properties the release is built unsigned.
val key = Properties().apply { rootProject.file("key.properties").takeIf { it.exists() }?.inputStream()?.use { load(it) } }

// Google Play takes an app bundle (gradle :app:bundleRelease) and sends each device only the parts it needs. So the bundle can also
// carry the library for Chromebooks, and nothing in it has to be compressed.
val forPlay = gradle.startParameter.taskNames.any { "bundle" in it.lowercase() }

android {
    namespace = "io.github.yovaraj_collab.blinkr"
    compileSdk = 36
    ndkVersion = "28.2.13676358"

    defaultConfig {
        applicationId = "io.github.yovaraj_collab.blinkr"
        minSdk = 29 // Android 10
        targetSdk = 36
        versionCode = 607
        versionName = "0.6.6"
        ndk { abiFilters += (findProperty("abis") as String? ?: if (forPlay) "arm64-v8a,armeabi-v7a,x86_64" else "arm64-v8a,armeabi-v7a").split(',') }
    }
    buildFeatures { buildConfig = true }
    signingConfigs {
        if (!key.isEmpty) create("own") {
            storeFile = rootProject.file(key.getProperty("file"))
            storePassword = key.getProperty("password")
            keyAlias = key.getProperty("alias")
            keyPassword = key.getProperty("password")
        }
    }
    buildTypes {
        release {
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard.pro")
            signingConfig = signingConfigs.findByName("own")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // The Rust library is compressed in the APK, which keeps the download small.
    packaging {
        jniLibs.useLegacyPackaging = !forPlay
        resources.excludes += listOf("okhttp3/internal/publicsuffix/*", "META-INF/**", "kotlin/**", "DebugProbesKt.bin")
    }
    androidResources { localeFilters += "en" }
    dependenciesInfo { includeInApk = false; includeInBundle = false }
    lint { checkReleaseBuilds = false }
}

kotlin { compilerOptions { jvmTarget = org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17 } }

dependencies {
    implementation("androidx.webkit:webkit:1.14.0")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    implementation("com.squareup.okhttp3:okhttp-dnsoverhttps:4.12.0")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
    testImplementation("com.squareup.okhttp3:mockwebserver:4.12.0")
}
