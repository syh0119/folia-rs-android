"""Verify the native consumer contract. Optionally inspect a real checkout and built packages."""
import argparse
from io import BytesIO
from pathlib import Path
import re
import subprocess
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from soda_contract import (ABI, BRIDGE, BINDING, HOST, HOST_PREFIX, JAVA_PREFIX, LIB, MIN_SDK,
                           NOTICES, ROOT, SO, java_contract, kotlin_contract, require_equal,
                           rust_contract, verify_sources)


class AndroidLibraryContract(unittest.TestCase):
    def test_instrumentation_matches_native_registry(self):
        registry = (ROOT / "rust/src/modes.rs").read_text(encoding="utf-8")
        fixture = (ROOT / "integration/sodapulse/FoliaStageInstrumentation.kt").read_text(encoding="utf-8")
        modes = {name: int(index) for index, name in re.findall(r'=\s*(\d+)\s*=>\s*"(\w+)"', registry)}

        def names(key):
            block = re.search(rf"val\s+{key}\s*=\s*listOf\(([^)]*)\)", fixture)
            self.assertIsNotNone(block, key)
            return re.findall(r'"([^"]+)"', block[1])

        native = names("names")
        fallback = names("fallbackNames")
        self.assertEqual(len(native), len(modes))
        self.assertEqual(dict(zip(native, range(len(native)))), modes)
        self.assertTrue(fallback)
        self.assertTrue(set(fallback).isdisjoint(modes))

    def test_both_entrypoints_and_notices(self):
        self.assertEqual(len(HOST), 15)
        self.assertEqual(len(verify_sources()), 15)

    def test_receiver_is_not_interchangeable(self):
        source = (ROOT / "rust/src/lib.rs").read_text(encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "receiver"):
            rust_contract(source.replace("_this: JObject", "_this: JClass"), HOST_PREFIX, "JObject")

    def test_missing_options_flag_is_not_binary_compatible(self):
        actual = dict(HOST, nativeOptions="(IFFFFZZZ)V")
        with self.assertRaisesRegex(ValueError, "nativeOptions"):
            require_equal("SodaPulse", HOST, actual)

    def test_legacy_library_name_is_part_of_the_contract(self):
        kotlin = 'package com.sodapulse.foliarsdemo\nobject NativeBridge { init { System.loadLibrary("wrong") } }'
        with self.assertRaisesRegex(ValueError, "loader"):
            kotlin_contract(kotlin)

    def test_optional_facade_uses_same_library_and_has_its_own_lyrics_api(self):
        facade = java_contract(BINDING.read_text(encoding="utf-8"))
        self.assertIn("nativeSetLyrics", facade)
        self.assertNotIn("nativeSetLiveLrc", facade)
        self.assertEqual(facade["nativePresentedFrames"], "()J")
        self.assertNotEqual(JAVA_PREFIX, HOST_PREFIX)


def verify_outputs(stage, aar):
    paths = {p.relative_to(stage).as_posix() for p in stage.rglob("*") if p.is_file()}
    native = f"jniLibs/{ABI}/{SO}"
    expected = {native} | {"assets/licenses/" + n for n in NOTICES}
    if paths != expected:
        raise ValueError(f"unexpected stage layout: {sorted(paths ^ expected)}")
    for notice in NOTICES:
        if (ROOT / "licenses" / notice).read_bytes() != (stage / "assets/licenses" / notice).read_bytes():
            raise ValueError(f"incorrect staged notice: {notice}")
    if not aar:
        return
    with ZipFile(aar) as archive:
        names = archive.namelist()
        binaries = [n for n in names if n.endswith(".so")]
        if binaries != [f"jni/{ABI}/{SO}"] or archive.read(binaries[0]) != (stage / native).read_bytes():
            raise ValueError("AAR and native stage must carry the same, single ARM64 library")
        manifest = ET.fromstring(archive.read("AndroidManifest.xml"))
        api_key = "{http://schemas.android.com/apk/res/android}minSdkVersion"
        sdk = manifest.find("uses-sdk")
        if sdk is None or sdk.get(api_key) != str(MIN_SDK) or manifest.find("application") is not None:
            raise ValueError("invalid minSdk or unexpected Android app components")
        for notice in NOTICES:
            if archive.read("assets/folia/licenses/" + notice) != (stage / "assets/licenses" / notice).read_bytes():
                raise ValueError(f"incorrect AAR notice: {notice}")
        with ZipFile(BytesIO(archive.read("classes.jar"))) as classes:
            if [n for n in classes.namelist() if n.endswith(".class")] != ["com/sodapulse/music/FoliaNative.class"]:
                raise ValueError("AAR must not carry a duplicate class for the host NativeBridge")
        rules = archive.read("proguard.txt").decode("utf-8")
        if not all(cls in rules for cls in ("com.sodapulse.music.FoliaNative", "com.sodapulse.foliarsdemo.NativeBridge")):
            raise ValueError("missing JNI keep rules")


def verify_host_classes(classpath):
    dump = subprocess.run(["javap", "-s", "-p", "-classpath", str(classpath), "com.sodapulse.foliarsdemo.NativeBridge"],
                          check=True, capture_output=True, text=True).stdout
    # 'final native', not static: Kotlin calls these on NativeBridge.INSTANCE.
    pattern = r"public final native [\w.\[\]]+ (native\w+)\([^)]*\);\s+descriptor:\s+(\S+)"
    require_equal("compiled SodaPulse bridge", HOST, dict(re.findall(pattern, dump)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--soda-root", type=Path, help=f"actual checkout containing {BRIDGE.as_posix()}")
    parser.add_argument("--stage", type=Path, help="check the built FOLIA_RS_STAGE")
    parser.add_argument("--aar", type=Path, help="compare the built AAR with --stage")
    parser.add_argument("--host-classes", type=Path, help="optional compiled NativeBridge classpath (directory or JAR)")
    args = parser.parse_args()
    if args.aar and not args.stage:
        parser.error("--aar requires --stage")
    suite = unittest.defaultTestLoader.loadTestsFromTestCase(AndroidLibraryContract)
    if not unittest.TextTestRunner().run(suite).wasSuccessful():
        raise SystemExit(1)
    if args.soda_root:
        verify_sources(args.soda_root)
        print(f"Live host: 15 instance JNI methods, {LIB} loader and license notices match.")
    if args.stage:
        verify_outputs(args.stage, args.aar)
        print("Native stage" + (" and AAR" if args.aar else "") + ": payload verified.")
    if args.host_classes:
        verify_host_classes(args.host_classes)
        print("Compiled NativeBridge: all 15 JVM method descriptors match.")


if __name__ == "__main__":
    main()
