import java.util.Properties

plugins {
    id("com.android.application")
}

// Ondertekening: op GitHub uit de geheime instellingen, lokaal uit
// ~/AndroidStudioProjects/homecontrol-release.properties (staat buiten de repo).
val localSigning = Properties().apply {
    val file = File(System.getProperty("user.home"), "AndroidStudioProjects/homecontrol-release.properties")
    if (file.exists()) file.inputStream().use { load(it) }
}
fun signing(name: String): String? = System.getenv(name) ?: localSigning.getProperty(name)

val buildNumber = System.getenv("GITHUB_RUN_NUMBER")?.toIntOrNull() ?: 1

android {
    namespace = "nl.tim.homecontrol"
    compileSdk = 37

    defaultConfig {
        applicationId = "nl.tim.homecontrol"
        minSdk = 28
        targetSdk = 37
        versionCode = buildNumber
        versionName = "1.0.$buildNumber"
        ndk { abiFilters += listOf("arm64-v8a") }
    }

    signingConfigs {
        create("release") {
            signing("HOMECONTROL_KEYSTORE")?.let { storeFile = file(it) }
            storePassword = signing("HOMECONTROL_KEYSTORE_PASSWORD")
            keyAlias = signing("HOMECONTROL_KEY_ALIAS")
            keyPassword = signing("HOMECONTROL_KEY_PASSWORD")
        }
    }

    buildTypes {
        release {
            isMinifyEnabled = false
            signingConfig = signingConfigs.getByName("release")
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    packaging { jniLibs { useLegacyPackaging = true } }
}
