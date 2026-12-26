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

## Widgets

Three Jetpack Glance widgets live in `app/src/main/java/app/mael/widget/`: **Inbox** (latest conversations, 4x2 and up),
**Unread count** and **Quick compose**. They read only the local cache (`WidgetState.kt` maps threads to rows; unit-tested),
redraw after a sync page, a push and sign-in/out (at most once per 15 s) and every 30 minutes through WorkManager. Each
Inbox/Unread widget keeps its own account and mailbox choice (`WidgetConfigStore`). Taps reuse the notification deep link
(`Notifier.ACTION_OPEN`) and `ACTION_COMPOSE`. Settings > Appearance > "Hide message content in widgets" removes senders
and subjects.

## Layout

- `app/src/main/java/app/mael/data/` – API client, auth (tokens encrypted with an Android Keystore key), proto types.
- `app/src/main/java/app/mael/ui/` – Compose screens; `ui/theme/MaelTokens.kt` and `res/values*/mael_colors.xml`
  are generated from `design/tokens.json` (`node design/generate.mjs`), never edited by hand.
- `google-services.json` (Firebase, push) goes in `app/` and is gitignored. Without it the app builds and runs with push off.
