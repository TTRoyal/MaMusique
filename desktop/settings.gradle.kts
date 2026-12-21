// App PC (Windows) : projet Gradle séparé de l'app Android.
// Build : ../gradlew -p desktop run   |   installeur : ../gradlew -p desktop packageMsi (sous Windows)
pluginManagement {
    repositories {
        mavenCentral()
        gradlePluginPortal()
        google()
    }
}
dependencyResolutionManagement {
    repositories {
        mavenCentral()
        google()
    }
}
rootProject.name = "MaMusique-PC"
