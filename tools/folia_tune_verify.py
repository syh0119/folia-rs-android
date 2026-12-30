"""Generate both Tune clock runs and check native output against the local WebGL build."""
import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

TOOLS = Path(__file__).resolve().parent
RUST = TOOLS.parent / "rust"
CASES = json.loads((TOOLS / "folia_tune_cases.json").read_bytes())
SIZES = ((896, 512), (512, 896))
STYLES = ("tune", "tune-player")
FIELDS = "scene act t cam x y walk trick cols rows speed lanes pose".split()


def generate(args):
    command = ["node", TOOLS / "folia_tune.cjs", args.checkout, RUST / "tests/lyrics.json",
               args.frames, args.modules, args.pixi]
    if args.chrome:
        command.append(args.chrome)
    subprocess.run(command, check=True)
    subprocess.run(
        ["cargo", "test", "--locked", "--offline", "--target", args.target,
         "--lib", "tune", "--", "--include-ignored", "--test-threads=1", "--nocapture"],
        cwd=RUST, env=dict(os.environ, FOLIA_FRAME_DIR=str(args.frames)), check=True,
    )


def actions(path):
    rows = json.loads(path.read_bytes())
    result = {}
    for character, trick, age, anchor, grid, actor in rows:
        key = character.lower(), trick.lower(), age
        if key in result:
            raise ValueError(f"{path.name}: duplicate action {key}")
        result[key] = anchor, grid, actor
    if len(result) != 8 * 31 * 6:
        raise ValueError(f"{path.name}: expected 1488 actions, got {len(result)}")
    return result


def metadata(path):
    data = json.loads(path.read_bytes())
    for name in ("act", "trick"):
        if data[name] is not None:
            data[name] = data[name].lower()
    for name in ("arms", "eyes"):
        data["pose"][name] = data["pose"][name].lower()
    return {key: data[key] for key in FIELDS}


def verify_frame(stem, w, h):
    reference = metadata(stem.with_suffix(".ref.json"))
    native = metadata(stem.with_suffix(".json"))
    for key in FIELDS:
        if native[key] != reference[key]:
            raise ValueError(f"{stem.name}: {key} {native[key]!r} != {reference[key]!r}")
    for kind, size in (("actor", 48 * 48 * 4), ("grid", native["cols"] * native["rows"] * 4)):
        expected = stem.with_suffix(f".ref.{kind}").read_bytes()
        actual = stem.with_suffix(f".{kind}").read_bytes()
        if len(actual) != size or actual != expected:
            raise ValueError(f"{stem.name}: {kind} bytes differ or size != {size}")
    if stem.with_suffix(".rgba").stat().st_size != w * h * 4:
        raise ValueError(f"{stem.name}: invalid Vulkan readback size")


def verify(frames):
    ref = actions(frames / "tune.ref.actions.json")
    native = actions(frames / "tune.actions.json")
    for key, expected in ref.items():
        if native.get(key) != expected:
            raise ValueError(f"action {key}: {native.get(key)} != {expected}")
    print(f"Matched {len(ref)} action anchors and grid/actor FNV32 pairs.", flush=True)
    if len({case["name"] for case in CASES}) != 16:
        raise ValueError("Expected 16 distinct Tune cases")
    for style in STYLES:
        for case in CASES:
            for w, h in SIZES:
                verify_frame(frames / f"{style}-{w}x{h}-{case['name']}", w, h)
        print(f"{style}: matched {len(CASES)*len(SIZES)} grids, actors, metadata and poses.", flush=True)
        subprocess.run([sys.executable, TOOLS / "folia_compare.py", frames, style], check=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("frames", type=Path, help="frame directory, comparison images go next to it")
    parser.add_argument("--check-only", action="store_true", help="verify an existing capture")
    parser.add_argument("--checkout", type=Path, help="Folia 0.8.6 source at dee99ca4")
    parser.add_argument("--modules", type=Path, help="node_modules containing esbuild")
    parser.add_argument("--pixi", type=Path, help="Pixi 8.21.0 pixi.min.js")
    parser.add_argument("--chrome", type=Path)
    parser.add_argument("--target", default="x86_64-pc-windows-msvc")
    args = parser.parse_args()
    args.frames = args.frames.resolve()
    if not args.check_only:
        if not (args.checkout and args.modules and args.pixi):
            parser.error("generation needs --checkout, --modules and --pixi")
        generate(args)
    verify(args.frames)


if __name__ == "__main__":
    main()
