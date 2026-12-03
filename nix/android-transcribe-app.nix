{
  lib,
  stdenv,
  fetchurl,
  gradle,
  jdk21_headless,
  mkShell,
  writeShellScriptBin,
  jq,
  sdkmanager,
  androidenv,
  cmake,
  cargoNdk,
  curl,
  naerskLib,
  rustToolchain,
}:

let
  ndkVersion = "29.0.14206865";
  projectSrc = lib.cleanSource ../.;

  androidComposition = androidenv.composeAndroidPackages {
    platformVersions = [ "35" ];
    buildToolsVersions = [ "34.0.0" "35.0.0" ];
    abiVersions = [ "arm64-v8a" ];
    ndkVersions = [ ndkVersion ];
    includeNDK = true;
    includeEmulator = false;
    includeSystemImages = false;
    includeSources = false;
  };

  androidSdk = androidComposition.androidsdk;
  androidHome = "${androidSdk}/libexec/android-sdk";
  androidNdk = "${androidHome}/ndk/${ndkVersion}";
  # Use the Nix-packaged AAPT2 binary instead of the Maven-hosted classifier
  # jars; the latter are host-specific and not runnable inside the Nix sandbox.
  aapt2Binary = "${androidHome}/build-tools/35.0.0/aapt2";

  modelFileName = "parakeet-unified-en-0.6b-Q4_K_M.gguf";
  modelFile = fetchurl {
    url = "https://huggingface.co/handy-computer/parakeet-unified-en-0.6b-gguf/resolve/main/${modelFileName}";
    hash = "sha256-qL894rOTvRTq1ahYw3SNXjsHog/eq907SY+6T0Y/qSk=";
  };

  rustLib = naerskLib.buildPackage {
    pname = "android-transcribe-rust-lib";
    version = "0.1.0";
    src = projectSrc;

    copyBins = false;
    copyLibs = false;
    doCheck = false;

    CARGO_BUILD_TARGET = "aarch64-linux-android";

    # transcribe-cpp-sys builds ggml with CMake, using the NDK compilers set
    # in preBuild. .cargo/config.toml adds the CPU flags.
    nativeBuildInputs = [ cmake ];

    cargoBuildOptions = opts:
      opts
      ++ [
        "--target"
        "aarch64-linux-android"
        "--lib"
      ];

    preBuild = ''
      hostToolchain="$(find ${androidNdk}/toolchains/llvm/prebuilt -mindepth 1 -maxdepth 1 -type d | head -n1)"

      clang="$hostToolchain/bin/aarch64-linux-android26-clang"
      clangxx="$hostToolchain/bin/aarch64-linux-android26-clang++"
      ar="$hostToolchain/bin/llvm-ar"
      ranlib="$hostToolchain/bin/llvm-ranlib"

      export PATH="$hostToolchain/bin:$PATH"
      export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$clang"
      export CARGO_TARGET_AARCH64_LINUX_ANDROID_AR="$ar"

      export CC_aarch64_linux_android="$clang"
      export CXX_aarch64_linux_android="$clangxx"
      export AR_aarch64_linux_android="$ar"
      export RANLIB_aarch64_linux_android="$ranlib"

      # CMake's Android platform support locates the NDK through these.
      export ANDROID_NDK_ROOT="${androidNdk}"
      export ANDROID_NDK="${androidNdk}"
    '';

    postInstall = ''
      libDir="$out/lib/arm64-v8a"
      mkdir -p "$libDir"

      cp "target/aarch64-linux-android/release/libandroid_transcribe_app.so" "$libDir/"

      hostToolchain="$(find ${androidNdk}/toolchains/llvm/prebuilt -mindepth 1 -maxdepth 1 -type d | head -n1)"
      cp "$hostToolchain/sysroot/usr/lib/aarch64-linux-android/libc++_shared.so" "$libDir/"
    '';
  };

  apkAndDeps =
    rec {
        apk = stdenv.mkDerivation {
          pname = "android-transcribe-app";
          version = "0.1.0";
          src = projectSrc;

          nativeBuildInputs = [
            gradle
            jdk21_headless
          ];

          mitmCache = gradleDeps;
          __darwinAllowLocalNetworking = true;

          dontUseGradleCheck = true;
          gradleBuildTask = "assembleRelease";
          gradleUpdateTask = "assembleRelease";
          gradleFlags = [
            "-x"
            "downloadModels"
            "-x"
            "cargoNdkBuild"
            "-Dorg.gradle.java.home=${jdk21_headless}"
            "-Pandroid.aapt2FromMavenOverride=${aapt2Binary}"
          ];

          preBuild = ''
            set -euo pipefail

            export HOME="$TMPDIR"
            export _JAVA_OPTIONS="-Duser.home=$TMPDIR ''${_JAVA_OPTIONS-}"
            export GRADLE_USER_HOME="$TMPDIR/gradle-home"
            export ANDROID_HOME="${androidHome}"
            export ANDROID_SDK_ROOT="$ANDROID_HOME"
            export ANDROID_NDK_HOME="${androidNdk}"
            mkdir -p "$HOME/.android"

            cat > local.properties <<EOF
            sdk.dir=$ANDROID_HOME
            EOF

            cp ${./release.keystore} release.keystore
            export STORE_PASS=android
            export KEY_ALIAS=release
            export KEY_PASS=android

            mkdir -p "app/src/main/jniLibs/arm64-v8a"
            ln -sf ${rustLib}/lib/arm64-v8a/libandroid_transcribe_app.so "app/src/main/jniLibs/arm64-v8a/libandroid_transcribe_app.so"
            ln -sf ${rustLib}/lib/arm64-v8a/libc++_shared.so "app/src/main/jniLibs/arm64-v8a/libc++_shared.so"

            mkdir -p "model_assets/src/main/assets"
            ln -sf ${modelFile} "model_assets/src/main/assets/${modelFileName}"
          '';

          installPhase = ''
            runHook preInstall
            mkdir -p "$out"
            cp app/build/outputs/apk/release/app-release.apk "$out/app-release.apk"

            mkdir -p "$out/nix-support"
            echo "file binary-dist $out/app-release.apk" > "$out/nix-support/hydra-build-products"
            runHook postInstall
          '';
        };

        gradleDeps = gradle.fetchDeps {
          pkg = apk;
          attrPath = null;
          data = ./gradle-deps.json;
        };
      };

  gradleDepsUpdateScript = writeShellScriptBin "update-gradle-deps" ''
    set -euo pipefail

    ${apkAndDeps.gradleDeps.passthru.updateScript}

    deps_file="nix/gradle-deps.json"
    tmp_file="$(mktemp)"
    # AGP records a mutable Google Play SDK Index snapshot during dependency
    # resolution. It is not required for the build because lint ships an
    # embedded offline snapshot fallback.
    ${jq}/bin/jq '
      del(.["https://maven.google.com"])
      | del(.["https://dl.google.com"]["play-sdk/index/snapshot"])
    ' "$deps_file" > "$tmp_file"
    mv "$tmp_file" "$deps_file"
  '';
in
{
  inherit (apkAndDeps)
    apk
    gradleDeps
    ;
  inherit
    rustLib
    modelFile
    ;

  inherit gradleDepsUpdateScript;

  shell = mkShell {
    packages = [
      rustToolchain
      cargoNdk
      cmake
      jdk21_headless
      gradle
      curl
      sdkmanager
      androidSdk
    ];

    shellHook = ''
      export JAVA_HOME="${jdk21_headless}"
      export ANDROID_HOME="${androidHome}"
      export ANDROID_SDK_ROOT="$ANDROID_HOME"
      export ANDROID_NDK_HOME="${androidNdk}"
      export ANDROID_NDK="$ANDROID_NDK_HOME"
      export GRADLE_OPTS="-Dorg.gradle.java.home=$JAVA_HOME ''${GRADLE_OPTS-}"

      if [ ! -f local.properties ]; then
        cat > local.properties <<EOF
sdk.dir=$ANDROID_HOME
EOF
      fi

      mkdir -p "$HOME/.android"
    '';
  };
}
