// Root Gradle configuration for multi-module Ironside Android workspace (ADR-0028):
// - `:ironside-shell` (`com.android.library`) -> reusable AAR containing Layer A/B JNI + Kotlin host
// - `:app` (`com.android.application`) -> runnable demo APK targeting arm64-v8a & x86_64

plugins {
    id("com.android.application") version "8.7.2" apply false
    id("com.android.library") version "8.7.2" apply false
    id("org.jetbrains.kotlin.android") version "2.0.21" apply false
}
