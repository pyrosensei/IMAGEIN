"""Read-only Pillow checks of real IMAGEIN CLI exports. Requires the .lab fixtures.

Run from the project root with Python 3.10+ and Pillow with WebP support:
    python -B tools/qa/contracts.py NEW-DIR path-to-evaluate.exe

Only evaluate writes images. Each request gets a fresh directory, even refusals.
"""
import argparse
import csv
from dataclasses import dataclass
from decimal import Decimal
from hashlib import sha256
from pathlib import Path
import subprocess

from PIL import Image, features


ROOT = Path(__file__).resolve().parents[2]
CARD = ROOT / ".lab/Field School.png"
PHOTO = ROOT / ".lab/Flowers.jpg"
INK = ROOT / ".lab/Signature.png"
FORMATS = {"jpg": "JPEG", "png": "PNG", "webp": "WEBP"}
REPORTS = {"errors.csv", "results.csv", "phases.csv"}


@dataclass(frozen=True)
class Case:
    name: str
    source: Path
    codec: str
    kb: str
    flags: str = ""
    size: tuple[int, int] | None = None
    setting: str = ""
    refusal: str = ""


def cases():
    crop = "--crop=31,27,321,215"
    pad = crop + " --exact=334x224 --pad="
    yield Case("odd-crop", CARD, "png", "500", crop, (321, 215))
    yield Case("clear-pad", CARD, "png", "500", pad + "transparent", (334, 224))
    yield Case("solid-pad", CARD, "png", "500", pad + "194B83", (334, 224))
    yield Case("exact", CARD, "png", "500", "--crop=31,27,600,400 --exact=300x200", (300, 200))
    yield Case("crop-resize", CARD, "png", "500", "--crop=31,27,601,407 --width=317", (317, 215))
    yield Case("keep-conflict", CARD, "png", "500", crop + " --keep",
               refusal="Keep original dimensions")
    yield Case("jpeg-q80", PHOTO, "jpg", "200", "--q=80", setting="Q80")
    yield Case("webp-q90", PHOTO, "webp", "200", "--q=90", setting="Q90")
    yield Case("deny-white", INK, "jpg", "200", refusal="solid background")
    yield Case("allow-white", INK, "jpg", "200", "--white", (660, 200))
    yield Case("alpha-webp", INK, "webp", "200", "--q=80", (660, 200), "Q80")
    yield Case("lossless", PHOTO, "jpg", "2000", "--lossless", (1970, 4160), "Same pixels")
    yield Case("lossless-refused", PHOTO, "jpg", "200", "--lossless",
               refusal="original pixels cannot be kept")
    yield Case("impossible", CARD, "jpg", "1", "--keep", refusal="Too small")
    # A strict ceiling excludes an original of exactly that size.
    size = INK.stat().st_size
    yield Case("equal-cap", INK, "auto", str(Decimal(size) / 1000), size=(660, 200))
    yield Case("reuse", INK, "auto", str(Decimal(size + 1) / 1000), size=(660, 200),
               setting="Original")


def check(condition, message):
    if not condition:
        raise AssertionError(message)


def fingerprint(path):
    info = path.stat()
    return info.st_size, info.st_mtime_ns, sha256(path.read_bytes()).hexdigest()


def read_rows(path):
    with path.open(encoding="utf-8-sig", newline="") as data:
        return list(csv.DictReader(data, strict=True))


def inspect_crop(case, src, dst):
    # No resizing here. Comparing every sample checks both the selection and
    # placement, including the extra pixel of padding on the right and bottom.
    left, top = (0, 0) if case.name == "odd-crop" else (6, 4)
    fill = (0, 0, 0, 0) if case.name == "clear-pad" else (25, 75, 131, 255)
    check(src.mode == "RGBA" and dst.mode in ("RGB", "RGBA"), "unexpected PNG mode")
    original, output = src.load(), dst.load()
    for y in range(dst.height):
        for x in range(dst.width):
            dx, dy = x - left, y - top
            wanted = original[31 + dx, 27 + dy] if 0 <= dx < 321 and 0 <= dy < 215 else fill
            actual = output[x, y]
            if len(actual) == 3:
                actual += (255,)
            if actual != wanted:
                raise AssertionError(f"pixel {x},{y} expected {wanted}, got {actual}")


def inspect_pixels(case, path, row):
    with Image.open(case.source) as src, Image.open(path) as dst:
        dst.load()
        check(dst.format == row["format"] == FORMATS[path.suffix[1:]], "wrong format/extension")
        orientation = dst.getexif().get(274, 1)
        check(1 <= orientation <= 8, "invalid EXIF orientation")
        upright = dst.size[::-1] if orientation >= 5 else dst.size
        check(upright == (int(row["width"]), int(row["height"])), "incorrect result dimensions")
        if case.size:
            check(upright == case.size, f"expected {case.size}, got {upright}")
        if case.name in ("odd-crop", "clear-pad", "solid-pad"):
            inspect_crop(case, src, dst)
        elif case.name == "lossless":
            # Same stored grid, identical RGB samples and identical EXIF transform
            # imply identical upright pixels without any Pillow editing or rotation.
            check(orientation == src.getexif().get(274) == 8, "lost phone orientation")
            check(src.size == dst.size and src.mode == dst.mode == "RGB", "changed sample grid")
            check(src.tobytes() == dst.tobytes(), "JPEG repack changed pixels")
        elif case.source == PHOTO:
            w, h = upright
            check(w <= 1970 and h <= 4160 and abs(w - h * 1970 / 4160) <= 0.51,
                  f"photo orientation or aspect changed: {upright}")
        elif case.name == "allow-white":
            check(dst.mode == "RGB" and min(dst.getpixel((0, 0))) >= 250, "background isn't white")
            check(dst.getextrema()[0][0] < 100, "missing ink")
        elif case.source == INK:
            check(src.mode == dst.mode == "RGBA", "missing alpha")
            check(src.tobytes()[3::4] == dst.tobytes()[3::4], "changed alpha samples")


def run(exe, out, case, original):
    folder = out / case.name
    command = [exe, folder, case.source, case.codec, case.kb, *case.flags.split()]
    proc = subprocess.run(command, cwd=ROOT, capture_output=True, text=True,
                          encoding="utf-8", errors="replace", timeout=120)
    check(fingerprint(case.source) == original, "input changed")
    check(proc.returncode == int(bool(case.refusal)), f"exit {proc.returncode}: {proc.stderr}")
    results = read_rows(folder / "results.csv")
    phases = read_rows(folder / "phases.csv")
    errors = read_rows(folder / "errors.csv")
    files = {path.name for path in folder.iterdir()}
    for entry in results + phases + errors:
        check(entry["sample"] == "custom" and entry["requested"] == case.codec
              and Decimal(entry["kb"]) == Decimal(case.kb), "wrong request in CSV")
    if case.refusal:
        check(not results and not phases and files == REPORTS, "unexpected output on refusal")
        check(len(errors) == 1 and case.refusal in errors[0]["error"], f"wrong refusal: {errors}")
        return {"outcome": "refused", "error": errors[0]["error"]}

    check(not errors and len(results) == len(phases) == 1, f"expected one export: {errors}")
    row, phase = results[0], phases[0]
    reuse = case.name == "reuse"
    check(row["reuse"] == str(reuse).lower(), "unexpected reuse decision")
    if case.setting:
        check(row["setting"] == case.setting, f"got setting {row['setting']}")
    if case.codec != "auto":
        check(row["format"] == FORMATS[case.codec], "ignored requested format")
    path = Path(row["path"])
    expected = case.source if reuse else folder / f"custom-{case.kb}-{case.codec}{path.suffix}"
    check(path == expected and path.is_file() and not path.is_symlink(), "incorrect export path")
    check(files == (REPORTS if reuse else REPORTS | {path.name}), f"unexpected files: {files}")
    count, _, digest = fingerprint(path)
    check(0 < count == int(row["bytes"]) < Decimal(case.kb) * 1000, "byte count or limit")
    check(row["source_sha256"] == original[2] and row["sha256"] == digest, "incorrect SHA-256")
    for field, expected in (("crop", "--crop=" in case.flags), ("padded", "--pad=" in case.flags),
                            ("flattened", "--white" in case.flags)):
        check(phase[field] == str(expected).lower(), f"incorrect {field} flag")
    inspect_pixels(case, path, row)
    return dict(row, outcome="reused" if reuse else "exported")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("new_dir", type=Path)
    parser.add_argument("evaluate", type=Path)
    args = parser.parse_args()
    exe = args.evaluate.resolve(strict=True)
    check(features.check("webp"), "Pillow requires WebP support")
    originals = {path: fingerprint(path) for path in (CARD, PHOTO, INK)}
    out = args.new_dir.resolve()
    out.mkdir()
    fields = "case source kb requested flags outcome format bytes width height setting sha256 source_sha256 error"
    pending = list(cases())
    with (out / "contracts.csv").open("x", newline="", encoding="utf-8") as report:
        writer = csv.DictWriter(report, fields.split(), extrasaction="ignore")
        writer.writeheader()
        for case in pending:
            try:
                result = run(exe, out, case, originals[case.source])
            except Exception as error:
                raise RuntimeError(f"{case.name} failed: {error}") from error
            result.update(case=case.name, source=case.source.name, kb=case.kb, requested=case.codec,
                          flags=case.flags, source_sha256=originals[case.source][2])
            writer.writerow(result)
            report.flush()
            print(case.name, result["outcome"], result.get("bytes", result.get("error")), flush=True)
    check({p.name for p in out.iterdir()} == {c.name for c in pending} | {"contracts.csv"},
          "unexpected run files")
    check(all(fingerprint(path) == info for path, info in originals.items()), "input changed")
    print(f"{len(pending)} contracts passed. Sources unchanged. Report in {out}")


if __name__ == "__main__":
    main()
