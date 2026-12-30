// Android 手机与 Wear OS 共享核心库 Gradle 构建定义。

plugins {
    id("com.android.library")
    id("org.jetbrains.kotlin.android")
}

android {
    namespace = "dev.codaomni.shared"
    if (project.findProperty("nativeAcceptance") == "true") {
        sourceSets.getByName("debug") {
            java.srcDir("src/acceptance/kotlin")
            manifest.srcFile("src/acceptance/AndroidManifest.xml")
        }
    }
    compileSdk = 36
    defaultConfig {
        minSdk = 26
    }
    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_17
        targetCompatibility = JavaVersion.VERSION_17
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

kotlin {
    compilerOptions {
        jvmTarget.set(org.jetbrains.kotlin.gradle.dsl.JvmTarget.JVM_17)
    }
}

dependencies {
    implementation("net.java.dev.jna:jna:5.18.1@aar")
    testRuntimeOnly("net.java.dev.jna:jna:5.18.1@jar")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.9.0")
    implementation("io.github.dokar3:quickjs-kt:1.0.1")
    testImplementation("io.github.dokar3:quickjs-kt-jvm:1.0.1")
    testImplementation("junit:junit:4.13.2")
    testImplementation("org.json:json:20240303")
}
