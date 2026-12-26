import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    alias(libs.plugins.android.application)
    alias(libs.plugins.kotlin.compose)
}

val appVersion = "0.1.0" // x-release-please-version

android {
    namespace = "dev.samuelba.temoto"
    compileSdk = 37

    defaultConfig {
        applicationId = "dev.samuelba.temoto"
        minSdk = 29
        targetSdk = 37
        versionName = appVersion
        versionCode = appVersion.split('.').map(String::toInt).let { (major, minor, patch) ->
            major * 1_000_000 + minor * 1_000 + patch
        }
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }

    buildFeatures { compose = true }
}

kotlin {
    compilerOptions { jvmTarget.set(JvmTarget.JVM_17) }
}

dependencies {
    implementation(project(":core:link"))

    implementation(platform(libs.androidx.compose.bom))
    implementation(libs.androidx.compose.material3)
    implementation(libs.androidx.core.ktx)
    implementation(libs.androidx.activity.compose)
    implementation(libs.androidx.lifecycle.runtime.compose)
}
