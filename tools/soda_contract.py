"""SodaPulse's native renderer ABI, independently pinned to the JVM descriptors."""
from pathlib import Path
import re
import subprocess

ROOT = Path(__file__).resolve().parents[1]
LIB = "folia_rs_demo"
SO = f"lib{LIB}.so"
ABI = "arm64-v8a"
MIN_SDK = 26
HOST_PREFIX = "Java_com_sodapulse_foliarsdemo_NativeBridge_"
JAVA_PREFIX = "Java_com_sodapulse_music_FoliaNative_"
BRIDGE = Path("android/app/src/main/kotlin/com/sodapulse/foliarsdemo/NativeBridge.kt")
BINDING = ROOT / "bindings/android/com/sodapulse/music/FoliaNative.java"
NOTICES = ("Folia-rust-AGPL-3.0.txt", "nebbia-strokes/ARPHICPL.TXT",
           "nebbia-strokes/COPYING.txt", "nebbia-strokes/NOTICE.txt")
SURFACE = "Landroid/view/Surface;"
STRING = "Ljava/lang/String;"
HOST = {
    "nativeInit": "()V",
    "nativeSurfaceCreated": f"({SURFACE}IIF)V",
    "nativeSurfaceChanged": f"({SURFACE}IIF)V",
    "nativeSurfaceDestroyed": "()V",
    "nativeOptions": "(IFFFFZZZZ)V",
    "nativeSetLiveLrc": f"({STRING * 3}JJZ{STRING})V",
    "nativeSetMode": "(I)V", "nativeSetBgMode": "(I)V",
    "nativeSetPaused": "(Z)V", "nativeSetCoverArt": "([BII)V",
    "nativePushPcm": "([F)V", "nativeSyncPlayback": "(JZ)V",
    "nativeModeId": f"({STRING})I", "nativePollStats": "()[F", "nativePresentedFrames": "()J",
}
JVM_TYPE = dict.fromkeys(("Unit", "void"), "V")
for aliases, descriptor in (
    (("Int", "int", "jint"), "I"), (("Long", "long", "jlong"), "J"),
    (("Float", "float", "jfloat"), "F"), (("Boolean", "boolean", "jboolean"), "Z"),
    (("String", "JString"), STRING), (("Surface", "JObject"), SURFACE),
    (("ByteArray", "byte[]", "JByteArray"), "[B"),
    (("FloatArray", "float[]", "JFloatArray", "jfloatArray"), "[F"),
):
    JVM_TYPE.update(dict.fromkeys(aliases, descriptor))


def require_equal(label, expected, actual):
    if expected != actual:
        keys = sorted(k for k in expected.keys() | actual.keys() if expected.get(k) != actual.get(k))
        raise ValueError(f"{label}: " + "; ".join(f"{k}: expected {expected.get(k)}, got {actual.get(k)}" for k in keys))


def descriptor(arguments, result):
    try:
        return "(" + "".join(JVM_TYPE[a] for a in arguments) + ")" + JVM_TYPE[result]
    except KeyError as e:
        raise ValueError(f"unrecognized JNI parameter/return type: {e}") from e


def rust_contract(source, prefix, receiver):
    methods = {}
    for name, args, ret in re.findall(
        r'#\[unsafe\(no_mangle\)\]\s*pub extern "system" fn ' + prefix + r"(\w+)\s*\(([^)]*)\)\s*(?:->\s*(\w+))?\s*\{", source
    ):
        types = [p.split(":", 1)[1].strip().rsplit("::", 1)[-1] for p in args.split(",") if p.strip()]
        if types[:2] != ["JNIEnv", receiver]:
            raise ValueError(f"{name}: wrong JNI environment/receiver: {types[:2]}")
        methods[name] = descriptor(types[2:], ret or "void")
    return methods


def require_loader(source, package, class_decl):
    if not (re.search(r"\bpackage\s+" + re.escape(package) + r"\b", source)
            and re.search(class_decl, source)
            and re.search(r'System\.loadLibrary\s*\(\s*"' + LIB + r'"\s*\)', source)):
        raise ValueError(f"{package}: wrong JNI class or loader; expected {SO}")


def kotlin_contract(source):
    require_loader(source, "com.sodapulse.foliarsdemo", r"\bobject\s+NativeBridge\b")
    if "@JvmStatic" in source:
        raise ValueError("NativeBridge's JNI receiver must be the Kotlin object instance")
    methods = {}
    for name, args, ret in re.findall(r"\bexternal\s+fun\s+(\w+)\s*\(([^)]*)\)(?:[ \t]*:[ \t]*(\w+))?", source):
        types = [arg.split(":")[1].strip() for arg in args.split(",") if arg.strip()]
        methods[name] = descriptor(types, ret or "Unit")
    return methods


def java_contract(source):
    require_loader(source, "com.sodapulse.music", r"\bclass\s+FoliaNative\b")
    return {name: descriptor([p.split()[0] for p in args.split(",") if p.strip()], ret)
            for ret, name, args in re.findall(r"public static native (\S+) (\w+)\s*\(([^)]*)\);", source)}


def verify_sources(soda_root=None):
    host_rs = (ROOT / "rust/src/lib.rs").read_text(encoding="utf-8")
    aar_rs = (ROOT / "rust/src/android_jni/aar.rs").read_text(encoding="utf-8")
    require_equal("Rust vs SodaPulse ABI", HOST, rust_contract(host_rs, HOST_PREFIX, "JObject"))
    facade = java_contract(BINDING.read_text(encoding="utf-8"))
    require_equal("Java facade vs Rust", facade, rust_contract(aar_rs, JAVA_PREFIX, "JClass"))
    for rel in NOTICES:
        if not (ROOT / "licenses" / rel).is_file() or not (ROOT / "licenses" / rel).stat().st_size:
            raise ValueError(f"missing or empty license: {rel}")
    if soda_root is not None:
        host = Path(soda_root)
        require_equal("live SodaPulse vs engine", HOST, kotlin_contract((host / BRIDGE).read_text(encoding="utf-8")))
        # Gradle gives the host's existing notices precedence over the external stage.
        bundled = host / "android/app/src/main/assets/licenses"
        if bundled.exists():
            for rel in NOTICES:
                def canonical(path):
                    return path.read_bytes().replace(b"\r\n", b"\n")
                if canonical(bundled / rel) != canonical(ROOT / "licenses" / rel):
                    raise ValueError(f"host would bundle different license text: {rel}")
    return facade


def verify_elf(path, readelf, facade):
    dump = subprocess.run([str(readelf), "--wide", "--file-header", "--program-headers", "--dynamic",
                           "--dyn-syms", "--notes", str(path)], check=True, capture_output=True,
                          encoding="utf-8").stdout
    if not all(re.search(p, dump) for p in (r"Class:\s+ELF64\b", r"Data:\s+.*little endian",
                                            r"Type:\s+DYN\b", r"Machine:\s+AArch64\b")):
        raise ValueError(f"not an Android arm64 shared library: {path}")
    loads = [line.split() for line in dump.splitlines() if line.lstrip().startswith("LOAD ")]
    if not loads or any(int(row[-1], 16) < 16384 or (int(row[1], 16)-int(row[2], 16)) % 16384 for row in loads):
        raise ValueError("ELF LOAD segments are not 16-KiB page compatible")
    if not re.search(r"\(SONAME\)[^\n]*\[" + re.escape(SO) + r"\]", dump):
        raise ValueError(f"ELF does not declare SONAME {SO}")
    note = re.search(r"NT_ANDROID_TYPE_IDENT\s+description data:\s*((?:[0-9a-fA-F]{2} ){3}[0-9a-fA-F]{2})", dump)
    if not note or int.from_bytes(bytes.fromhex(note[1]), "little") != MIN_SDK:
        raise ValueError(f"requires an NDK API {MIN_SDK} build; check the linker's API suffix")
    exports = set(re.findall(r"\bFUNC\s+GLOBAL\s+DEFAULT\s+\d+\s+(Java_\w+)\s*$", dump, re.MULTILINE))
    expected = {HOST_PREFIX + k for k in HOST} | {JAVA_PREFIX + k for k in facade}
    if exports != expected:
        raise ValueError(f"ELF JNI export mismatch: missing={sorted(expected-exports)}, extra={sorted(exports-expected)}")
