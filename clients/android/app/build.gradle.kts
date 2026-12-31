// Android 手机与平板纯原生客户端 Gradle 构建配置（Jetpack Compose + Media3，支持全架构单一通用包与可选 ABI 分包）。

plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.android")
    id("org.jetbrains.kotlin.plugin.compose")
}

val enableAbiSplits = project.findProperty("enableAbiSplits")?.toString()?.equals("true", ignoreCase = true) == true
val robolectricSdk34 by configurations.creating { isTransitive = false }
val robolectricSdk35 by configurations.creating { isTransitive = false }
val robolectricDepsDir = layout.buildDirectory.dir("robolectric-deps")
val syncRobolectricSdks by tasks.registering(Sync::class) {
    from(robolectricSdk34, robolectricSdk35)
    into(robolectricDepsDir)
}

android {
    namespace = "dev.codaomni.android"
    compileSdk = 36
    // 通用调用库还携带过时架构，避免系统误判这些设备也能运行脚本引擎。
    packaging.jniLibs.excludes += setOf("lib/armeabi/**", "lib/mips/**", "lib/mips64/**")
    defaultConfig {
        applicationId = "dev.codaomni.android"
        minSdk = 26
        testInstrumentationRunner = "androidx.test.runner.AndroidJUnitRunner"
        targetSdk = 35
        versionCode = 22
        versionName = "0.1.22"
        buildConfigField("boolean", "SEGMENT_TIMING", (project.findProperty("segmentTiming") == "true").toString())
    }
    buildFeatures {
        compose = true
        buildConfig = true
    }
    lint {
        disable += "NullSafeMutableLiveData"
    }
    testOptions.unitTests {
        isIncludeAndroidResources = true
        all {
            it.dependsOn(syncRobolectricSdks)
            it.systemProperty("robolectric.offline", "true")
            it.systemProperty("robolectric.dependency.dir", robolectricDepsDir.get().asFile.absolutePath)
        }
    }
    if (enableAbiSplits) {
        splits {
            abi {
                isEnable = true
                reset()
                include("arm64-v8a", "armeabi-v7a", "x86_64")
                isUniversalApk = true
            }
        }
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
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.robolectric:robolectric:4.14.1")
    robolectricSdk34("org.robolectric:android-all-instrumented:14-robolectric-10818077-i7")
    robolectricSdk35("org.robolectric:android-all-instrumented:15-robolectric-12650502-i7")
    testImplementation(platform("androidx.compose:compose-bom:2025.01.00"))
    testImplementation("androidx.compose.ui:ui-test-junit4")
    androidTestImplementation(platform("androidx.compose:compose-bom:2025.01.00"))
    androidTestImplementation("androidx.compose.ui:ui-test-junit4")
    androidTestImplementation("androidx.test:runner:1.6.2")
    debugImplementation("androidx.compose.ui:ui-test-manifest")
    implementation(platform("androidx.compose:compose-bom:2025.01.00"))
    implementation("androidx.activity:activity-compose:1.10.0")
    implementation("androidx.window:window:1.3.0")
    implementation("androidx.compose.ui:ui")
    implementation("androidx.compose.material3:material3")
    implementation("androidx.compose.material:material-icons-extended")
    implementation("androidx.lifecycle:lifecycle-viewmodel-compose:2.8.7")
    implementation("androidx.webkit:webkit:1.12.1")
    implementation("androidx.media3:media3-exoplayer:1.5.1")
    implementation("androidx.media3:media3-exoplayer-hls:1.5.1")
    implementation("androidx.media3:media3-session:1.5.1")
    implementation("io.github.kyant0:backdrop:1.0.6")
    implementation("io.github.kyant0:capsule:2.1.3")
}
