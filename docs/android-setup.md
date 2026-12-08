# Android development setup (Windows)

How to build and run the Mael Android app on a Windows PC. The Android project lands in M6; until then
you can follow Parts 1, 2 and 4 to get the tools and the Firebase project ready.

Versions below are the ones the project will target. If the Android issue pins different versions,
`android/README.md` wins.

## 1. Install Android Studio

1. Download the current stable **Android Studio** from <https://developer.android.com/studio> and run the installer.
2. On first launch choose **Standard** setup. It installs the Android SDK, platform tools and the emulator.
3. Android Studio ships its own JDK (JetBrains Runtime). Use it: **Settings → Build, Execution, Deployment → Build Tools → Gradle → Gradle JDK = "jbr-17"** (or the version the project asks for). You do not need to install Java separately.
4. Open **Settings → Languages & Frameworks → Android SDK** and tick:
   - SDK Platform: **Android SDK Platform 37.2** (the project's `compileSdk`, see `android/app/build.gradle.kts`). Tick *Show Package Details* to see the minor versions.
   - SDK Tools: *Android SDK Build-Tools*, *Platform-Tools*, *Emulator*, *Android SDK Command-line Tools*.
5. Keep the SDK on a local drive with about 15 GB free (SDK, emulator images, Gradle cache).

## 2. Run on a device

Pick one. A real phone is faster and shows true gesture and battery behaviour.

### Option A: your phone

1. On the phone: **Settings → About phone**, tap **Build number** seven times, then enable **Developer options → USB debugging**.
2. Plug it in with a data cable and accept the "Allow USB debugging" prompt.
3. Check from a terminal: `adb devices`. The phone should be listed as `device` (not `unauthorized`).
   `adb` lives in `%LOCALAPPDATA%\Android\Sdk\platform-tools`; add that folder to your PATH or run it by full path.
4. Optional: **Developer options → Wireless debugging** works without a cable after pairing.

### Option B: emulator

1. **Tools → Device Manager → Create device**: choose a Pixel (for example Pixel 8), then a system image for the project's `targetSdk` (x86_64, Google APIs). Download it, finish, press play.
2. Emulator acceleration needs Windows Hypervisor Platform (see Troubleshooting).

## 3. Open and run the project

1. **File → Open** and select the `android/` folder of your clone. Wait for Gradle sync to finish.
2. Pick the device in the toolbar and press **Run** (green triangle).
3. From a terminal you can also run `./gradlew installDebug` in `android/` (use `gradlew.bat` in cmd/PowerShell).
4. Before the first run, copy `google-services.json` into `android/app/` (Part 4). It is gitignored.
5. The app talks to your Mael server; set its public URL on the login screen. From the emulator, the host PC is `10.0.2.2`.

## 4. Firebase (push notifications, ADR 0008)

Push uses FCM data messages. It is free and needs a Google account.

1. Open <https://console.firebase.google.com>, **Add project**, name it `mael`. Analytics can be off.
2. **Project settings → Your apps → Add app → Android**. Package name: `app.mael`. Nickname optional. Register the app.
3. Download `google-services.json` and place it at `android/app/google-services.json`. Do not commit it.
4. For the server, go to **Project settings → Service accounts → Generate new private key**. A JSON file downloads.
5. Give the server that file: mount it into the container and set `MAEL_FCM_CREDENTIALS=/run/secrets/fcm.json` (path inside the container). See `deploy/.env.example` once it exists. Treat the file like a password.
6. Debug and release builds can use different package suffixes later; if so, register each in Firebase and download a fresh `google-services.json`.

Without `google-services.json` the app still builds and runs; push is simply off (no token, no notification prompt).

### Checking push on the phone

1. Rebuild and install after adding the file, sign in, and allow notifications when asked.
2. Send yourself a mail from someone you have written to before (People). A notification arrives within a few seconds, grouped under the account, with **Done**, **Mark read** and **Reply**.
3. Tap **Done** with the app closed: the notification disappears and the conversation leaves the inbox on the web. **Reply** sends a short text answer (no quote or signature) and marks the conversation read.

## 5. Releasing

Pushing a `v*` tag (for example `v0.2.0`) runs `.github/workflows/release.yml`. After the Windows app, its `android` job builds the release APK, signs it with your release key and attaches `mael-<version>.apk` to the same GitHub release. The version comes from the tag: `v0.2.0` gives versionName `0.2.0` and versionCode `200` (major × 10000 + minor × 100 + patch). A pre-release tag such as `v0.2.0-rc5` keeps `-rc5` in the name and has the same code as the final release.

### One-time setup

1. Make the release key once, on your PC, and keep it outside the repo (Android Studio's JDK has `keytool`):

   ```powershell
   & "C:\Program Files\Android\Android Studio\jbr\bin\keytool.exe" -genkeypair -v -keystore "$HOME\mael-release.jks" -alias mael -keyalg RSA -keysize 4096 -validity 10000
   ```

   Back the `.jks` file and its passwords up somewhere safe (a password manager). Every future update must be signed with this same key, or phones refuse to install it over the old version.
2. In GitHub, **Settings → Secrets and variables → Actions → New repository secret**, add:

   | Secret | Value |
   |---|---|
   | `ANDROID_KEYSTORE_BASE64` | The keystore as base64: `[Convert]::ToBase64String([IO.File]::ReadAllBytes("$HOME\mael-release.jks")) \| Set-Clipboard`, then paste |
   | `ANDROID_KEYSTORE_PASSWORD` | The keystore password |
   | `ANDROID_KEY_ALIAS` | `mael` (the `-alias` above) |
   | `ANDROID_KEY_PASSWORD` | The key password (the same as the keystore password if you pressed Enter when asked) |
   | `GOOGLE_SERVICES_JSON` | `android/app/google-services.json` (Part 4) as base64, the same way as the keystore, so the released app has push |

Until any of these secrets is set, the job skips with a notice and the release has no APK (the server and Windows parts are unaffected); with only some of them set, it stops with an error naming them all. R8's `mapping.txt` for each release is kept as a workflow artifact (90 days), to read crash stack traces.

### Installing a release on a phone

Download the APK from the release page on the phone and open it (allow installing from your browser when asked). A phone that has the debug build from Android Studio must uninstall it first: the two are signed with different keys, so one cannot update the other. Uninstalling removes only the phone's local copy and the sign-in; your mail, settings and drafts stay on the server, so signing in again brings everything back.

## Troubleshooting

| Symptom | Fix |
|---|---|
| Emulator says "WHPX / Hyper-V not available" or is very slow | Turn on **Windows Hypervisor Platform** (Windows Features) and virtualisation in BIOS/UEFI (Intel VT-x, AMD-V / SVM). Reboot. Hyper-V itself can stay on. |
| Emulator fails to start next to VirtualBox/VMware | Update them to versions that support WHPX, or close them while the emulator runs. |
| `adb devices` shows nothing | Try another cable (some are charge-only), another USB port, and revoke USB debugging authorisations on the phone, then replug. |
| `unauthorized` in `adb devices` | Unlock the phone and accept the prompt; if it never appears, toggle USB debugging. |
| Phone not detected at all | Install the manufacturer's USB driver, or the Google USB Driver from the SDK Manager (SDK Tools tab), then pick it in Device Manager. |
| `adb` is not recognised | Add `%LOCALAPPDATA%\Android\Sdk\platform-tools` to PATH and reopen the terminal. |
| Gradle sync fails on JDK | Set Gradle JDK to the bundled `jbr` in Settings (Part 1, step 3). |
| No notifications after a rebuild | Check that `android/app/google-services.json` exists (Part 4, step 3), notifications are allowed for Mael, and the server has `MAEL_FCM_CREDENTIALS`. |
| App cannot reach the server from the emulator | Use `https://<your public host>` or `http://10.0.2.2:8080` for a local server; check the nginx WebSocket settings in `deploy/nginx.example.conf`. |
