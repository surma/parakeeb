# Offline Voice Input (Android)

An offline, privacy-focused voice input keyboard and live subtitle tool for Android, built with Rust.

[<img src="https://i.ibb.co/q0mdc4Z/get-it-on-github.png"
alt="Get it on GitHub"
height="80">](https://github.com/notune/android_transcribe_app/releases/latest)
[<img src="https://play.google.com/intl/en_us/badges/images/generic/en-play-badge.png"
alt="Get it on Google Play"
height="80">](https://play.google.com/store/apps/details?id=dev.notune.transcribe)

## Features

- **Offline Transcription:** Uses NVIDIA's Parakeet Unified model to transcribe speech entirely on-device.
- **Streaming:** Text appears in the text field while you speak.
- **Supported Languages:** English
- **Voice Input Keyboard** Use your voice as a text field input method.
- **Live Subtitles:** Real-time captions for any audio/video playing on your device.
- **Privacy-First:** No audio data leaves your device.
- **Rust Backend:** Native code using [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp) (ggml).

## Screenshots
<p float="left">
  <img src=".screenshots/screenshot_home.png" width="30%" />
  <img src=".screenshots/screenshot_ime.png" width="30%" />
  <img src=".screenshots/screenshot_subtitles.png" width="30%" /> 
</p>

## Prerequisites

| Dependency | Installation |
|---|---|
| **JDK 17** | Android Studio (bundled) or `sudo pacman -S jdk17-openjdk` |
| **Android SDK** | Via Android Studio or `sdkmanager` |
| **Android NDK** | `sdkmanager "ndk;28.0.13004108"` |
| **Rust** | [rustup.rs](https://rustup.rs) + `rustup target add aarch64-linux-android` |
| **cargo-ndk** | `cargo install cargo-ndk` |
| **CMake** | Builds the native transcribe.cpp library |

`nix develop` provides all of these.

### Local Configuration

Create a `local.properties` file in the project root (this file is gitignored):

```properties
sdk.dir=/path/to/your/Android/Sdk
```

If your default Java is not JDK 17, uncomment and set `org.gradle.java.home` in `gradle.properties`:

```properties
org.gradle.java.home=/path/to/jdk17
# Examples:
#   /opt/android-studio/jbr          (Android Studio bundled JBR)
#   /usr/lib/jvm/java-17-openjdk     (System JDK 17)
```

## Building

### Debug APK
```bash
./gradlew assembleDebug
# Output: app/build/outputs/apk/debug/app-debug.apk
```

### Release APK
```bash
./gradlew assembleRelease
# Output: app/build/outputs/apk/release/app-release.apk
```

### Release AAB (Google Play)
```bash
./gradlew bundleRelease
# Output: app/build/outputs/bundle/release/app-release.aab
```

### Signing

For release builds, place a `release.keystore` in the project root and set these environment variables:

```bash
export KEY_ALIAS=release
export KEY_PASS=yourpassword
export STORE_PASS=yourpassword
```

### Model Assets

The Parakeet Unified EN 0.6B model (GGUF, Q4_K_M, 477 MB) is downloaded from HuggingFace during the first build via a Gradle task. Its checksum is verified with SHA-256. No manual download is needed.

### Streaming

The keyboard feeds audio into a buffered stream while you speak. The stream uses the model's most accurate window (5.6 s left context, 1.04 s chunk, 1.04 s lookahead), so text trails speech by about 2 seconds. ggml is built for Armv8.2-A with dot-product and fp16 instructions (see `.cargo/config.toml`).

## Project Structure

```
├── app/
│   └── src/main/
│       ├── AndroidManifest.xml
│       ├── java/dev/notune/transcribe/   # Android Java code
│       ├── res/                          # Resources (layouts, drawables, etc.)
│       └── jniLibs/                      # Native .so files (built by cargo-ndk)
├── src/                                  # Rust source code (cdylib)
├── model_assets/                         # Asset pack with the model (downloaded at build time)
├── Cargo.toml                            # Rust workspace
├── build.gradle.kts                      # Root Gradle config
├── app/build.gradle.kts                  # App module config (AGP 8.7.3)
├── settings.gradle.kts
├── gradle.properties
└── fastlane/metadata/android/            # F-Droid metadata
```

## Acknowledgments

- **Speech Model:** [Parakeet Unified EN 0.6B](https://huggingface.co/nvidia/parakeet-unified-en-0.6b) by NVIDIA.
    - GGUF conversion by [handy-computer](https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf).
    - Licensed under the [NVIDIA Open Model License](https://www.nvidia.com/en-us/agreements/enterprise-software/nvidia-open-model-license/).
- **Inference Backend:** [transcribe.cpp](https://github.com/handy-computer/transcribe.cpp).

## License

[MIT](LICENSE)
