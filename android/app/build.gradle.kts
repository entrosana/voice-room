// Voice Room for Android: a native app (Kotlin + LiveKit Android SDK). The
// audio runs in the app itself; the website is only asked for a join token.
plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "com.entrosana.voiceroom"
    compileSdk = 34
    // librnnoise.so ("Strong" noise suppression, 2.9): RNNoise in C, src/main/cpp. NDK and CMake are in
    // ~/android-toolchain/sdk (ndk/26.1.10909125, cmake/3.22.1).
    ndkVersion = "26.1.10909125"
    externalNativeBuild { cmake { path = file("src/main/cpp/CMakeLists.txt"); version = "3.22.1" } }

    defaultConfig {
        applicationId = "com.entrosana.voiceroom"
        minSdk = 26
        targetSdk = 34
        versionCode = (project.findProperty("vcode") as String?)?.toInt() ?: 26        // 1 browser wrapper, 2+ native; same key, so each installs over the last
        versionName = "2.18.3"
        // The site the app talks to (join.php, notify.php, updates). Fixed for release builds;
        // a debug build can be pointed at a test server: -Psite=http://10.0.2.2:8791 (debug only, below).
        buildConfigField("String", "SITE", "\"https://voice.entrosana.com\"")
        // Where on that site the updater looks (Updater.BASE): download/ is what is published. A test build can be
        // given a folder of its own (-Pupdates=download/onetap/), so that what lies there is offered to it alone.
        // The site answers 404 for every address it has no rule for (deploy/vps/nginx/voice.conf): such a folder
        // needs a rule of its own there for as long as the test runs (README.md, "One-tap test version").
        val updates = (project.findProperty("updates") as String?) ?: "download/"
        require(Regex("^([A-Za-z0-9_-]+/)+$").matches(updates)) { "-Pupdates: folders on the site, ending in /" }
        buildConfigField("String", "UPDATES", "\"$updates\"")
        // One-tap test version, not published. The two version lines at the top of this block stay as main has
        // them, so that a new release there merges in without a conflict; the test version takes its own from
        // them: one above the published versionCode, and the published name with "-onetap1" (the form of the name
        // was agreed with the owner, 2026-11-23). An update test needs a second, newer build:
        // -Pvcode=<two above the published one> -Pvname=<published name>-onetap2. The next release has to be
        // above both once they are on a phone.
        if (project.findProperty("vcode") == null) versionCode = (versionCode ?: 0) + 1
        versionName = (project.findProperty("vname") as String?) ?: "$versionName-onetap1"
        // Phones: 64- and 32-bit ARM. WebRTC is ~12 MB per CPU type, so the
        // emulator ones are left out unless asked for (-Pabis=x86_64 for a test build).
        ndk {
            abiFilters += ((project.findProperty("abis") as String?)?.split(",")
                ?: listOf("arm64-v8a", "armeabi-v7a"))
        }
    }

    signingConfigs {
        create("release") {
            storeFile = file(System.getenv("VR_KEYSTORE") ?: "missing.jks")
            storePassword = System.getenv("VR_KS_PASS")
            keyAlias = "voiceroom"
            keyPassword = System.getenv("VR_KS_PASS")
        }
    }
    buildTypes {
        debug {
            (project.findProperty("site") as String?)?.let { site ->
                require(Regex("^https?://[A-Za-z0-9.:-]+$").matches(site)) { "-Psite: scheme://host[:port], no path" }
                buildConfigField("String", "SITE", "\"$site\"")
            }
        }
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("release")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions { jvmTarget = "17" }
    buildFeatures { buildConfig = true }
    // WebRTC's native library is most of the app; packed compressed it is a far
    // smaller download (unpacked once at install).
    packaging { jniLibs { useLegacyPackaging = true } }
}

dependencies {
    implementation("io.livekit:livekit-android:2.28.1")
    // the WebRTC build livekit-android 2.28.1 resolves to; named so Sender.java and the audio sinks compile against it
    implementation("io.github.webrtc-sdk:android-prefixed:144.7559.09")
    implementation("androidx.core:core-ktx:1.13.1")
    implementation("androidx.appcompat:appcompat:1.7.0")
    implementation("androidx.lifecycle:lifecycle-service:2.8.4")
    implementation("androidx.lifecycle:lifecycle-runtime-ktx:2.8.4")
    implementation("com.google.android.material:material:1.12.0")
    implementation("com.squareup.okhttp3:okhttp:4.12.0")
    // join notifications (FCM); no google-services plugin: res/values/firebase.xml carries the config
    implementation(platform("com.google.firebase:firebase-bom:33.7.0"))
    implementation("com.google.firebase:firebase-messaging")
    // PrivateKeyTest (JVM): the private-room key derivation against the server side's vectors
    testImplementation("junit:junit:4.13.2")
}
