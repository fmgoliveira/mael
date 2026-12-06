# android

Native Mael app: Kotlin, Jetpack Compose, Material 3 themed by the design tokens.
Setup guide for a Windows PC: [`docs/android-setup.md`](../docs/android-setup.md).

| | |
|---|---|
| Package | `app.mael` |
| minSdk / targetSdk / compileSdk | 26 / 37 / 37.2 (install **Android SDK Platform 37.2** in the SDK Manager) |
| JDK | 17 or newer (Android Studio's bundled `jbr` works) |
| Build | Gradle 9 wrapper, Kotlin DSL, version catalog in `gradle/libs.versions.toml` |

## Checks

```
./gradlew lint testDebugUnitTest assembleDebug
```

`gradlew.bat` in PowerShell/cmd. CI runs the same in `.github/workflows/android.yml`.

## Layout

- `app/src/main/java/app/mael/data/` – API client, auth (tokens encrypted with an Android Keystore key), proto types.
- `app/src/main/java/app/mael/ui/` – Compose screens; `ui/theme/MaelTokens.kt` and `res/values*/mael_colors.xml`
  are generated from `design/tokens.json` (`node design/generate.mjs`), never edited by hand.
- `google-services.json` (Firebase, push) goes in `app/` and is gitignored. Without it the app builds and runs with push off.
