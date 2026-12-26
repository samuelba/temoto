pluginManagement {
    repositories {
        google()
        mavenCentral()
        gradlePluginPortal()
    }
}

dependencyResolutionManagement {
    repositoriesMode.set(RepositoriesMode.FAIL_ON_PROJECT_REPOS)
    repositories {
        google()
        mavenCentral()
    }
}

rootProject.name = "Temoto"

include(":app")
include(":core:model")
include(":core:domain")
include(":core:link")
include(":core:data")
include(":core:designsystem")
include(":core:testing")
include(":feature:deck")
include(":feature:pairing")
include(":feature:settings")
