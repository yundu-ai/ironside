plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
}

val ironsideAndroidAbis = (providers.gradleProperty("ironside.android.abis").orNull ?: "arm64-v8a,x86_64")
    .split(",")
    .map { it.trim() }
    .filter { it.isNotEmpty() }

android {
    namespace = "ai.yundu.ironside.demo"
    compileSdk = 35

    defaultConfig {
        applicationId = "ai.yundu.ironside.demo"
        minSdk = 26
        targetSdk = 35
        versionCode = 1
        versionName = "0.6.0"
        ndk {
            abiFilters += ironsideAndroidAbis
        }
    }

    buildFeatures {
        buildConfig = true
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    kotlinOptions {
        jvmTarget = "17"
    }
}

dependencies {
    implementation(project(":ironside-shell"))
}
