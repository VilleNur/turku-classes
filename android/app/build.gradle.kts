plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

// One version number for the program, the Plasma widget and the phone app: 3.1.2 is version code 30102.
val version3 = Regex("""(?m)^version = "(\d+)\.(\d+)\.(\d+)"""").find(file("../../core/Cargo.toml").readText())!!.groupValues.drop(1)

android {
    namespace = "fi.todayclasses"
    compileSdk { version = release(37) { minorApiLevel = 2 } }
    buildToolsVersion = "37.0.0"

    defaultConfig {
        applicationId = "fi.todayclasses"
        minSdk = 31
        targetSdk = 36
        versionCode = version3.fold(0) { code, n -> code * 100 + n.toInt() }
        versionName = version3.joinToString(".")
        // ./build.sh test: a second app beside the real one, with its own settings.
        if (project.hasProperty("testApp")) applicationIdSuffix = ".test"
        ndk { abiFilters += "arm64-v8a" }
    }
    buildTypes {
        release {
            isDebuggable = project.hasProperty("testApp")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"))
            // Never from a store, so the local debug key is enough. An update needs the same key.
            signingConfig = signingConfigs.getByName("debug")
        }
    }
    buildFeatures { compose = true }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    // The timetable program must exist as a real file to be started.
    packaging { jniLibs { useLegacyPackaging = true; keepDebugSymbols += "**/libtodayclasses.so" } }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.12.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.core:core-ktx:1.17.0")
    implementation("androidx.activity:activity-compose:1.13.1")
    implementation("androidx.lifecycle:lifecycle-runtime-compose:2.10.0")
    implementation("androidx.glance:glance-appwidget:1.2.0")
    implementation("androidx.glance:glance-material3:1.2.0")
    implementation("androidx.work:work-runtime-ktx:2.12.0")
}
