plugins {
    id("com.android.application")
    id("org.jetbrains.kotlin.plugin.compose")
}

val daemon = rootDir.resolve("../../daemon")
val libraries = layout.buildDirectory.dir("rust")
val figures = layout.buildDirectory.dir("figures")

android {
    namespace = "nudgeling"
    compileSdk = 37
    ndkVersion = "30.0.16248370"

    defaultConfig {
        // Only for the trial; the name for the store is not decided.
        applicationId = "io.github.snowwhiteoakheart.nudgeling.trial"
        minSdk = 30
        targetSdk = 37
        versionCode = 1
        versionName = "trial"
        ndk { abiFilters += listOf("arm64-v8a", "x86_64") }
    }

    buildFeatures { compose = true }

    // The figure is packed already.
    androidResources { noCompress += "vrm" }

    sourceSets["main"].apply {
        jniLibs.directories.add(libraries.get().asFile.path)
        assets.directories.add(figures.get().asFile.path)
    }
}

dependencies {
    implementation(platform("androidx.compose:compose-bom:2026.09.00"))
    implementation("androidx.compose.material3:material3")
    implementation("androidx.activity:activity-compose:1.13.0")
}

// Always optimized: figures and clothes are too slow to judge otherwise.
val buildRust by tasks.registering(Exec::class) {
    workingDir = daemon
    environment("ANDROID_NDK_HOME", androidComponents.sdkComponents.ndkDirectory.get().asFile.path)
    commandLine(
        "cargo", "ndk", "-t", "arm64-v8a", "-t", "x86_64", "-P", "30",
        "-o", libraries.get().asFile.path,
        "build", "--release", "--lib", "-p", "nudgeling-mobile",
    )
}

val copyFigure by tasks.registering(Copy::class) {
    from(rootDir.resolve("../../avatars/snowwhite_oakheart.vrm"))
    into(figures)
}

tasks.named("preBuild") { dependsOn(buildRust, copyFigure) }
