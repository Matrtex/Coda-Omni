// Wear OS 安卓手表纯原生客户端 Gradle 构建配置（Compose for Wear OS + Media3 ExoPlayer 真播放）。

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

android {
    namespace = "dev.codaomni.wear"
    compileSdk = 36
    // 通用调用库还携带过时架构，避免系统误判这些设备也能运行脚本引擎。
    packaging.jniLibs.excludes += setOf("lib/armeabi/**", "lib/mips/**", "lib/mips64/**")
    defaultConfig {
        applicationId = "dev.codaomni.wear"
        minSdk = 30
        targetSdk = 35
        versionCode = 21
        versionName = "0.1.21"
    }
    buildFeatures {
        compose = true
    }
    signingConfigs {
        create("release") {
            val ksPath = System.getenv("CODA_KEYSTORE_PATH")
            if (!ksPath.isNullOrBlank() && file(ksPath).exists()) {
                storeFile = file(ksPath)
                storePassword = System.getenv("CODA_KEYSTORE_PASSWORD") ?: ""
                keyAlias = System.getenv("CODA_KEY_ALIAS") ?: ""
                keyPassword = System.getenv("CODA_KEY_PASSWORD") ?: ""
            }
        }
    }
    buildTypes {
        getByName("release") {
            isMinifyEnabled = false
            val ksPath = System.getenv("CODA_KEYSTORE_PATH")
            signingConfig = if (!ksPath.isNullOrBlank() && file(ksPath).exists()) {
                signingConfigs.getByName("release")
            } else {
                signingConfigs.getByName("debug")
            }
        }
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    implementation(project(":shared"))
    implementation("androidx.activity:activity-compose:1.10.0")
    implementation("androidx.wear.compose:compose-material:1.4.0")
    implementation("androidx.wear.compose:compose-foundation:1.4.0")
    implementation("androidx.media3:media3-exoplayer:1.5.1")
}
