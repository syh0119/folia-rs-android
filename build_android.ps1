$ErrorActionPreference = 'Stop'

$tcBin = "$env:USERPROFILE\.rustup\toolchains\1.99.0-x86_64-pc-windows-msvc\bin"
$env:RUSTC = "$tcBin\rustc.exe"
$env:CARGO = "$tcBin\cargo.exe"
$env:JAVA_HOME = "D:\WorkBuddy\_tools\jdk21\jdk-21.0.13.1+2"
$env:ANDROID_HOME = "D:\WorkBuddy\_tools\android-sdk"
$env:GRADLE_USER_HOME = "D:\WorkBuddy\_tools\gradle-home"
$env:PATH = "$tcBin;D:\WorkBuddy\_tools\android-sdk\platform-tools;$env:JAVA_HOME\bin;D:\WorkBuddy\_tools\gradle-8.11.1\bin;" + $env:PATH

Write-Host "[1/4] Building Rust arm64-v8a release cdylib..."
Push-Location "f:\gemini\folia_rs_demo\rust"
& $env:CARGO build --release --target aarch64-linux-android
if ($LASTEXITCODE -ne 0) { throw "Cargo build failed" }
Pop-Location

$jniDir = "f:\gemini\folia_rs_demo\android\app\src\main\jniLibs\arm64-v8a"
New-Item -ItemType Directory -Force -Path $jniDir | Out-Null
Copy-Item "f:\gemini\folia_rs_demo\rust\target\aarch64-linux-android\release\libfolia_rs_demo.so" "$jniDir\libfolia_rs_demo.so" -Force

Write-Host "[2/4] Building Android Release APK..."
Push-Location "f:\gemini\folia_rs_demo\android"
& "D:\WorkBuddy\_tools\gradle-8.11.1\bin\gradle.bat" assembleRelease --no-daemon
if ($LASTEXITCODE -ne 0) { throw "Gradle assembleRelease failed" }
Pop-Location

$apk = "f:\gemini\folia_rs_demo\android\app\build\outputs\apk\release\app-release.apk"
Write-Host "[3/4] Installing APK to device 465a9a9f..."
adb -s 465a9a9f install -r -t $apk
if ($LASTEXITCODE -ne 0) { throw "ADB install failed" }

Write-Host "[4/4] Launching via cmd package resolve-activity + am start..."
adb -s 465a9a9f shell "am force-stop com.sodapulse.foliarsdemo"
$act = (adb -s 465a9a9f shell "cmd package resolve-activity --brief com.sodapulse.foliarsdemo" | Select-Object -Last 1).Trim()
Write-Host "Resolved activity: $act"
adb -s 465a9a9f shell "am start -n $act"
