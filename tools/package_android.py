#!/usr/bin/env python3
"""Build the native stage consumed by SodaPulse, optionally also the Android AAR."""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
from zipfile import ZIP_DEFLATED, ZIP_STORED, ZipFile

from soda_contract import ABI, BINDING as JAVA, LIB, MIN_SDK, NOTICES, ROOT, SO, verify_elf, verify_sources

CRATE = ROOT / "rust"
TARGET = "aarch64-linux-android"
LINKER_ENV = "CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER"
MANIFEST = f"""<manifest xmlns:android="http://schemas.android.com/apk/res/android"
    package="com.sodapulse.folia">
    <uses-sdk android:minSdkVersion="{MIN_SDK}"/>
</manifest>
"""
RULES = ("-keep class com.sodapulse.music.FoliaNative { *; }\n"
         "-keep class com.sodapulse.foliarsdemo.NativeBridge { native <methods>; }\n")


def latest(parent, pattern):
    if not parent or not parent.is_dir():
        return None
    versions = [(tuple(map(int, m[1].split("."))), item)
                for item in parent.iterdir() if item.is_dir()
                for m in [re.fullmatch(pattern, item.name)] if m]
    return max(versions)[1] if versions else None


def executable(value):
    # Keep the Windows path returned by `which`. Cargo is commonly a rustup
    # shim there, and Path.resolve() follows that shim to rustup.exe. The
    # package command must invoke the shim as `cargo`, so only canonicalize
    # paths on platforms where doing so does not change the executable name.
    path = shutil.which(str(value))
    if not path:
        raise ValueError(f"executable not found: {value}")
    return os.path.abspath(path) if os.name == "nt" else str(Path(path).resolve())


def sdk_root(env):
    value = env.get("ANDROID_HOME") or env.get("ANDROID_SDK_ROOT")
    return Path(value).resolve() if value else None


def android_jar(override, env):
    if override:
        path = override.resolve()
    else:
        sdk = sdk_root(env)
        platform = latest(sdk / "platforms" if sdk else None, r"android-(\d+(?:\.\d+)*)")
        path = platform / "android.jar" if platform else None
    if not path or not path.is_file():
        raise ValueError("set ANDROID_HOME to an Android SDK with an installed platform, or pass --android-jar")
    return path


def native_env(args):
    env = os.environ.copy()
    sdk = sdk_root(env)
    ndk = args.ndk or env.get("ANDROID_NDK_HOME") or env.get("ANDROID_NDK_ROOT")
    linker = args.linker or (None if args.ndk else env.get(LINKER_ENV))
    if not ndk and not linker:
        ndk = latest(sdk / "ndk" if sdk else None, r"(\d+(?:\.\d+)*)")
    if ndk:
        host = {"win32": "windows", "darwin": "darwin", "linux": "linux"}.get(sys.platform)
        prebuilt = Path(ndk).resolve() / "toolchains/llvm/prebuilt"
        bins = sorted(prebuilt.glob(f"{host}-*/bin")) if host else []
        if not bins:
            raise ValueError(f"no NDK host toolchain for {sys.platform} in {prebuilt}")
        bin_dir = bins[0]
        suffix = ".cmd" if os.name == "nt" else ""
        linker = linker or bin_dir / f"{TARGET}{MIN_SDK}-clang{suffix}"
        env.setdefault("AR_aarch64_linux_android", str(bin_dir / ("llvm-ar.exe" if os.name == "nt" else "llvm-ar")))
        env.setdefault("CXX_aarch64_linux_android", str(bin_dir / f"{TARGET}{MIN_SDK}-clang++{suffix}"))
    if not linker:
        raise ValueError("pass --ndk or --linker, or set ANDROID_NDK_HOME, ANDROID_HOME, or " + LINKER_ENV)
    env[LINKER_ENV] = executable(linker)
    env.setdefault("CC_aarch64_linux_android", env[LINKER_ENV])
    return env


def build_native(args, env):
    cmd = [executable(args.cargo), "build", "--locked", "--release", "--lib", "--target", TARGET,
           "--message-format=json-render-diagnostics"]
    if args.offline:
        cmd.append("--offline")
    dest = args.target_dir or env.get("CARGO_TARGET_DIR")
    if dest:
        cmd.extend(["--target-dir", str(Path(dest).resolve())])
    # Read Cargo's actual artifact path, including an implicit target-dir from Cargo config.
    artifact = None
    with subprocess.Popen(cmd, cwd=CRATE, env=env, stdout=subprocess.PIPE, encoding="utf-8") as proc:
        for line in proc.stdout:
            msg = json.loads(line)
            if msg.get("reason") == "compiler-artifact" and msg["target"]["name"] == LIB:
                for filename in msg["filenames"]:
                    path = Path(filename)
                    if path.name == SO:
                        artifact = path if path.is_absolute() else CRATE / path
        if proc.wait():
            raise RuntimeError("Cargo build failed")
    if not artifact or not artifact.is_file():
        raise RuntimeError(f"Cargo did not produce {SO}")
    return artifact


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--soda-root", type=Path, help="verify the actual SodaPulse Kotlin ABI and bundled notices")
    parser.add_argument("--stage-only", action="store_true", help="native stage only; no JDK/Android platform JAR needed")
    parser.add_argument("--stage-dir", type=Path, default=ROOT / "dist/sodapulse-stage", help="dedicated native staging directory")
    parser.add_argument("--output", type=Path, default=ROOT / "dist/folia-sodapulse.aar")
    parser.add_argument("--offline", action="store_true", help="do not access the network for Cargo dependencies")
    parser.add_argument("--android-jar", type=Path, help="compile-only Android SDK platform android.jar")
    parser.add_argument("--ndk", type=Path, help="Android NDK root (auto-detected under ANDROID_HOME if unset)")
    parser.add_argument("--linker", help=f"Android ARM64 API {MIN_SDK} clang driver override")
    parser.add_argument("--target-dir", type=Path, help="Cargo build directory (defaults to Cargo's normal setting)")
    parser.add_argument("--cargo", default=os.environ.get("CARGO") or "cargo", help="Cargo executable")
    args = parser.parse_args()
    env = native_env(args)
    facade = verify_sources(args.soda_root)
    readelf = Path(env[LINKER_ENV]).with_name("llvm-readelf.exe" if os.name == "nt" else "llvm-readelf")
    if not readelf.is_file():
        raise ValueError("the Android linker must have the NDK llvm-readelf next to it")
    native = build_native(args, env)
    verify_elf(native, readelf, facade)
    license_dir = ROOT / "licenses"
    licenses = [license_dir / rel for rel in NOTICES]
    stage = args.stage_dir.resolve()
    stage_files = {Path("jniLibs") / ABI / SO: native}
    stage_files.update({Path("assets/licenses") / rel: license_dir / rel for rel in NOTICES})
    # A stage is a dedicated source set. Never package someone else's library, remove
    # arbitrary contents or publish a partially written shared object.
    if stage.exists():
        for item in stage.rglob("*"):
            if item.is_symlink() or (hasattr(item, "is_junction") and item.is_junction()):
                raise ValueError(f"links are not allowed in the stage: {item}")
            if item.is_file() and item.relative_to(stage) not in stage_files:
                raise ValueError(f"not a dedicated Folia stage (unexpected file): {item}")
    for rel, src in stage_files.items():
        dest = stage / rel
        dest.parent.mkdir(parents=True, exist_ok=True)
        with tempfile.NamedTemporaryFile(dir=dest.parent, delete=False) as temp:
            tmp = Path(temp.name)
        try:
            shutil.copyfile(src, tmp)
            tmp.replace(dest)
        finally:
            tmp.unlink(missing_ok=True)
    print(f"FOLIA_RS_STAGE={stage}")
    if args.stage_only:
        return
    sdk_jar = android_jar(args.android_jar, env)
    jdk = env.get("JAVA_HOME")
    javac = executable(Path(jdk) / "bin" / ("javac.exe" if os.name == "nt" else "javac")) if jdk else executable("javac")
    output = args.output.resolve()
    if output.suffix.lower() != ".aar":
        raise ValueError("--output must name an .aar file")
    output.parent.mkdir(parents=True, exist_ok=True)
    # The previous archive survives any compiler or packaging failure.
    with tempfile.TemporaryDirectory(dir=output.parent) as stage:
        work = Path(stage)
        classes = work / "classes"
        classes.mkdir()
        subprocess.run([javac, "--release", "8", "-encoding", "UTF-8", "-classpath", str(sdk_jar),
                        "-d", str(classes), str(JAVA)], check=True)
        if not (classes / "com/sodapulse/music/FoliaNative.class").is_file():
            raise RuntimeError("binding did not compile to com.sodapulse.music.FoliaNative")
        jar = work / "classes.jar"
        with ZipFile(jar, "w", ZIP_DEFLATED) as z:
            for compiled in sorted(classes.rglob("*.class")):
                z.write(compiled, compiled.relative_to(classes).as_posix())
        aar = work / "out.aar"
        with ZipFile(aar, "w", ZIP_DEFLATED) as z:
            z.writestr("AndroidManifest.xml", MANIFEST)
            z.write(jar, "classes.jar", compress_type=ZIP_STORED)
            z.writestr("proguard.txt", RULES)
            z.writestr("R.txt", "")
            z.write(native, f"jni/{ABI}/{SO}", compress_type=ZIP_STORED)
            for notice in licenses:
                z.write(notice, "assets/folia/licenses/" + notice.relative_to(license_dir).as_posix())
        aar.replace(output)
    print(output)


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.CalledProcessError) as err:
        sys.exit(f"package_android: {err}")
