plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
    alias(libs.plugins.kotlin.serialization)
    alias(libs.plugins.ksp)
}

// Push needs a Firebase project; the file is personal and gitignored (docs/android-setup.md, Part 4).
// Without it the app builds and runs, and push stays off.
if (file("google-services.json").exists()) {
    apply(plugin = libs.plugins.google.services.get().pluginId)
}

// A release build takes its version from the tag: `-PmaelVersion=0.2.0` (release.yml passes the tag
// without its `v`; a pre-release label such as `-rc1` is kept in the name and left out of the code).
// versionCode = major * 10000 + minor * 100 + patch, so 0.2.0 is 200.
val maelVersion = (findProperty("maelVersion") as String?)?.removePrefix("v") ?: "0.2.0"
val maelVersionCode = Regex("""^(\d+)\.(\d+)\.(\d+)""").find(maelVersion)?.destructured
    ?.let { (major, minor, patch) -> major.toInt() * 10000 + minor.toInt() * 100 + patch.toInt() }
    ?: error("maelVersion must start with MAJOR.MINOR.PATCH, got '$maelVersion'")

// Release signing comes from the environment only (release.yml writes the keystore from repo secrets;
// docs/android-setup.md, "Releasing"). Without MAEL_KEYSTORE the release build is left unsigned.
val releaseKeystore = System.getenv("MAEL_KEYSTORE")?.takeIf { it.isNotBlank() }?.let { file(it) }

android {
    namespace = "app.mael"
    // Newest stable platform (37.2); Compose 1.13 needs at least 37.1.
    compileSdk {
        version = release(37) { minorApiLevel = 2 }
    }

    defaultConfig {
        // `-PmaelAppIdSuffix=.test` installs a debug build next to the signed app (separate data, no push).
        applicationId = "app.mael" + ((findProperty("maelAppIdSuffix") as String?).orEmpty())
        minSdk = 26
        targetSdk = 37
        versionCode = maelVersionCode
        versionName = maelVersion
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
    }

    signingConfigs {
        if (releaseKeystore != null) {
            create("release") {
                storeFile = releaseKeystore
                storePassword = System.getenv("MAEL_KEYSTORE_PASSWORD")
                keyAlias = System.getenv("MAEL_KEY_ALIAS")
                keyPassword = System.getenv("MAEL_KEY_PASSWORD")
            }
        }
    }

    buildTypes {
        release {
            if (releaseKeystore != null) signingConfig = signingConfigs.getByName("release")
            isMinifyEnabled = true
            isShrinkResources = true
            proguardFiles(getDefaultProguardFile("proguard-android-optimize.txt"), "proguard-rules.pro")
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

    lint {
        warningsAsErrors = false
        abortOnError = true
        checkDependencies = true
    }

    // The web composer's bodies for fixed inputs (web/fixtures): the editor device test must match them.
    sourceSets.getByName("androidTest").assets.directories.add("../../web/fixtures")
    // Room schema history, read by MigrationTestHelper.
    sourceSets.getByName("androidTest").assets.directories.add("$projectDir/schemas")

    testOptions {
        unitTests.isReturnDefaultValues = true
    }
}

ksp {
    // Room schema history, for migration tests once the cache schema changes.
    arg("room.schemaLocation", "$projectDir/schemas")
}

dependencies {
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
    implementation(libs.androidx.lifecycle.viewmodel.compose)
    implementation(libs.androidx.navigation.compose)
    implementation(libs.androidx.lifecycle.process)
    implementation(libs.androidx.datastore.preferences)
    implementation(libs.androidx.room.runtime)
    implementation(libs.androidx.room.ktx)
    ksp(libs.androidx.room.compiler)
    implementation(libs.androidx.work.runtime)
    // Home-screen widgets (Inbox, Unread count, Quick compose).
    implementation(libs.androidx.glance.appwidget)

    implementation(platform(libs.compose.bom))
    implementation(libs.compose.ui)
    implementation(libs.compose.material3)
    implementation(libs.compose.ui.tooling.preview)
    debugImplementation(libs.compose.ui.tooling)

    // Push (#60); inert unless the build has a google-services.json.
    implementation(platform(libs.firebase.bom))
    implementation(libs.firebase.messaging)

    implementation(libs.okhttp)
    implementation(libs.kotlinx.serialization.json)
    implementation(libs.kotlinx.coroutines.android)

    testImplementation(libs.junit)
    testImplementation(libs.kotlinx.coroutines.test)
    testImplementation(libs.okhttp.mockwebserver)

    androidTestImplementation(libs.androidx.test.runner)
    androidTestImplementation(libs.androidx.test.ext.junit)
    androidTestImplementation(libs.androidx.room.testing)
    androidTestImplementation(platform(libs.compose.bom))
    androidTestImplementation(libs.compose.ui.test.junit4)
    debugImplementation(libs.compose.ui.test.manifest)
}
