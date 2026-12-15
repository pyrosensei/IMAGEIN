"""Compare two fixed evaluators on an independent, frozen text holdout.

From the project root on Windows, with Pillow, NumPy and the existing metric and crop tools:
  python -B tools/qa/text_holdout.py --check
  python -B tools/qa/text_holdout.py RUN-NAME target/release/examples/evaluate.exe

Use a different run name each time. Inspect blind/ at 100% and record the
middle/right preference before reading key.csv or pairs.csv. The left panel
is always the source. No images are created or modified by Python.
"""
import argparse
from contextlib import redirect_stdout
from io import StringIO
import json
from pathlib import Path
import re

import holdouts as suite


FOLDER = suite.V3 / "text-holdout"
FIXTURE = FOLDER / "slip.png"
PIN = "be8368ca5279ef773799ca3138c6162a10d2b71d1c2a6867e5272ba70eb2b29b"
BOX = (691, 581, 425, 211)
LIMITS = (50, 100, 137)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", action="store_true", help="Only check pins and read the fixture")
    parser.add_argument("name", nargs="?")
    parser.add_argument("candidate", type=Path, nargs="?")
    args = parser.parse_args()
    if args.check:
        if args.name or args.candidate:
            parser.error("--check takes no other arguments")
    elif not args.candidate or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,55}", args.name or ""):
        parser.error("Provide a new short run name and the candidate evaluator path")

    # Use the existing small-type auditor unchanged, including crop measurements,
    # independent Pillow decoding, the two matched fast-ssim2 grids and Rust strips.
    # Overrides are process-local. No existing suite data or settings are written.
    suite.FIXTURES = {"type": (FIXTURE, (1200, 1450), BOX)}
    suite.PINNED = {"type": PIN}
    suite.LIMITS = LIMITS
    inputs = suite.manifest()
    suite.check(inputs["type"]["bytes"] > max(LIMITS) * 1000, "Original fits a limit")
    frozen = json.loads((suite.RUNS / "baseline/manifest.json").read_text(encoding="utf-8"))
    binaries = {"v02": suite.STOCK, "metric": suite.qa.METRIC, "detail": suite.DETAIL}
    pins = {name: suite.qa.sha(path) for name, path in binaries.items()}
    suite.check(pins["v02"] == frozen["evaluator_sha256"] == suite.STOCK_HASH, "v0.2 changed")
    for name in ("metric", "detail"):
        suite.check(pins[name] == frozen[name + "_sha256"], f"{name} changed")
    if args.check:
        print(PIN)
        return

    binaries["candidate"] = args.candidate.resolve(strict=True)
    pins["candidate"] = suite.qa.sha(binaries["candidate"])
    dest = FOLDER / args.name
    dest.mkdir()
    record = dict(inputs=inputs, limits_kb=LIMITS, crop_xywh=BOX, sha256=pins,
                  executables={name: str(path) for name, path in binaries.items()},
                  pillow=suite.PIL.__version__, numpy=suite.np.__version__)
    (dest / "manifest.json").write_text(json.dumps(record, indent=2) + "\n", encoding="utf-8")

    for name in ("v02", "candidate"):
        folder = dest / name
        folder.mkdir()
        suite.evaluate(folder, binaries[name])
        suite.check(inputs == suite.manifest(), f"Source changed during {name}")

    cache, rows = {}, {}
    for name in ("v02", "candidate"):
        rows[name], refused = suite.audit(dest / name, inputs, cache)
        suite.check(not refused, f"{name} refused requests: {refused}")
        suite.write_csv(dest / (name + ".csv"), rows[name])
    # The regular suite prints a win/loss count. Keep that in report.md until
    # after the blind inspection.
    with redirect_stdout(StringIO()):
        suite.compare(dest, rows["v02"], rows["candidate"])
    suite.check(inputs == suite.manifest(), "Source changed during comparison")
    for name, path in binaries.items():
        suite.check(suite.qa.sha(path) == pins[name], f"{name} changed during run")
    print("Inspect first:", dest / "blind")


if __name__ == "__main__":
    main()
