// Android 手机与 Wear OS 共享核心库 Gradle 构建定义。

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "dev.codaomni.shared"
    compileSdk = 35
    defaultConfig {
        minSdk = 26
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
    }
    kotlinOptions {
        jvmTarget = "17"
    }
    testOptions {
        unitTests.all { testTask ->
            testTask.testLogging {
                events("passed", "skipped", "failed")
                exceptionFormat = org.gradle.api.tasks.testing.logging.TestExceptionFormat.FULL
                showStandardStreams = true
            }
        }
    }
}

dependencies {
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    implementation("io.github.dokar3:quickjs-kt:1.0.0-alpha13")
    testImplementation("io.github.dokar3:quickjs-kt-jvm:1.0.0-alpha13")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
