pluginManagement { repositories { google(); mavenCentral(); gradlePluginPortal() } }
dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
        // livekit-android needs com.github.davidliu:audioswitch, published on JitPack only
        maven { url = uri("https://jitpack.io") }
    }
}
rootProject.name = "voice-room"
include(":app")
