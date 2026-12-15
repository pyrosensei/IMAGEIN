"""Frozen local QA for six holdouts. Never overwrites fixtures or a prior run.

Run from the project root using Pillow, NumPy, and the compiled scoring and crop helpers.
  .\\tools\\qa\\fixtures-v03.ps1  # once if the synthetic samples are absent
  python -B tools/qa/holdouts.py baseline
  python -B tools/qa/holdouts.py final --candidate target/release/examples/evaluate.exe
The two CC0 inputs are unmodified chelsea.png and grass.png from scikit-image
v0.24.0/skimage/data in .lab/v03/fixtures. Both SHA-256 digests are pinned.
Reports and QA images stay under .lab/v03/holdouts. No network or GUI is used.
"""
import argparse
import csv
import json
import math
from pathlib import Path
import re
import secrets
import subprocess

import numpy as np
import PIL
from PIL import Image

import quality as qa

ROOT = qa.ROOT
V3 = ROOT / ".lab/v03"
RUNS = V3 / "holdouts"
STOCK = ROOT / ".lab/baseline-0.2.0/bin/evaluate.exe"
DETAIL = STOCK.with_name("detail.exe")
STOCK_HASH = "0ea1b48356d5c0faf9674b3317671e6369cabbf5527bfc2ed15d880c7dfece1c"
LIMITS = (50, 100, 137, 200, 500)
FIXTURES = {
    "fur": (V3/"fixtures/chelsea.png", (451, 300), (100, 55, 245, 178)),
    "foliage": (V3/"fixtures/grass.png", (512, 512), (134, 127, 247, 207)),
    "type": (RUNS/"fixtures/tiny-type.png", (1433, 895), (31, 99, 346, 177)),
    "gradient": (RUNS/"fixtures/gradient.png", (1457, 967), (471, 240, 348, 212)),
    "alpha": (RUNS/"fixtures/edges.png", (1217, 733), (219, 180, 344, 254)),
    "turned": (RUNS/"fixtures/turned.jpg", (971, 1603), (195, 379, 334, 249)),
}
PINNED = {
    "fur": "596aa1e7cb875eb79f437e310381d26b338a81c2da23439704a73c4651e8c4bb",
    "foliage": "b6b6022426b38936c43a4ac09635cd78af074e90f42ffa8227ac8b7452d39f89",
}


def check(cond, message):
    if not cond:
        raise RuntimeError(message)


def read_csv(file):
    with file.open(encoding="utf-8-sig", newline="") as stream:
        return list(csv.DictReader(stream))


def write_csv(file, rows, columns=None):
    with file.open("x", newline="", encoding="utf-8") as stream:
        output = csv.DictWriter(stream, fieldnames=columns or list(rows[0]))
        output.writeheader()
        output.writerows(rows)


def manifest():
    files = {}
    for sample, (path, dims, _) in FIXTURES.items():
        digest = qa.sha(path)
        if sample in PINNED:
            check(digest == PINNED[sample], f"Unexpected CC0 fixture hash for {sample}")
        with Image.open(path) as image:
            orientation = image.getexif().get(274, 1)
        check(orientation == (6 if sample == "turned" else 1), f"Orientation of {sample}")
        check(qa.load(path)[1].size == dims, f"Wrong source dimensions for {sample}")
        files[sample] = {"source": path.relative_to(ROOT).as_posix(),
                         "sha256": digest, "bytes": path.stat().st_size,
                         "width": dims[0], "height": dims[1], "orientation": orientation}
    return files


def evaluate(folder, executable):
    for sample, (path, _, _) in FIXTURES.items():
        command = [executable, folder/sample, path, "auto", ",".join(map(str, LIMITS))]
        run = subprocess.run(command, cwd=ROOT, capture_output=True, timeout=180,
                             creationflags=subprocess.CREATE_NO_WINDOW |
                             subprocess.BELOW_NORMAL_PRIORITY_CLASS)
        (folder/(sample+".log")).write_bytes(run.stdout + run.stderr)
        if run.returncode:
            # A declared refusal is recorded by the audit. Crashes are always errors.
            check((folder/sample/"errors.csv").exists() and
                  read_csv(folder/sample/"errors.csv"), f"Failed {sample}. See {sample}.log")
        print("Encoded", folder.name, sample, flush=True)


def verify(sample, record, parent, inputs):
    source, (w, h), _ = FIXTURES[sample]
    identity = inputs[sample]
    _, ref = qa.load(source)
    image = Path(record["path"])
    kb = int(record["kb"])
    tag = f"{parent.name}/{sample}/{kb}"
    reused = record["reuse"] == "true"
    check(record["requested"] == "auto" and record["sample"] == "custom", tag)
    check(record["reuse"] in ("true", "false"), f"{tag} invalid reuse")
    check(reused == (identity["bytes"] < kb * 1000), f"{tag} avoidable conversion")
    if reused:
        check(image.samefile(source), f"{tag} reused unexpected file")
    else:
        check(image.resolve().parent == (parent/sample).resolve() and
              not image.samefile(source), f"{tag} unsafe new file path")
    byte_count = image.stat().st_size
    check(0 < byte_count == int(record["bytes"]) < kb * 1000, f"{tag} size")
    check(qa.sha(image) == record["sha256"] and record["source_sha256"] ==
          identity["sha256"] == qa.sha(source), f"{tag} digest")
    fmt, actual = qa.load(image)
    check(fmt == Image.registered_extensions()[image.suffix.lower()] ==
          record["format"], f"{tag} output codec")
    x, y = actual.size
    check((x, y) == (int(record["width"]), int(record["height"])), f"{tag} dimensions")
    check(x <= w and y <= h and abs(x*h - y*w) <= max(w, h), f"{tag} geometry")
    alpha = actual.getchannel("A")
    alpha_check, alpha_mae = "opaque", ""
    # GDI+ can also anti-alias the perimeter of an otherwise opaque gradient.
    # Derive the test from the original alpha plane, never just the label.
    reference_alpha = ref.getchannel("A")
    if reference_alpha.getextrema()[0] < 255:
        check(fmt in ("PNG", "WEBP"), f"{tag} unexpected flatten")
        target = reference_alpha
        if ref.size == actual.size:
            check(target.tobytes() == alpha.tobytes(), f"{tag} altered alpha")
            alpha_check, alpha_mae = "exact", 0
        else:
            expected = np.asarray(qa.view(target, actual.size), dtype=np.int16)
            observed = np.asarray(alpha, dtype=np.int16)
            alpha_mae = round(float(np.abs(expected-observed).mean()), 4)
            # Independent resampling need not agree to the bit.
            check(alpha_mae <= 2 and
                  abs(int(observed.min()) - int(expected.min())) <= 6 and
                  abs(int(observed.max()) - int(expected.max())) <= 6,
                  f"{tag} alpha drift")
            alpha_check = "scaled"
    else:
        check(alpha.getextrema() == (255, 255), f"{tag} introduced transparency")
    if sample == "turned":
        # Verify color markers at opposite ends, independent of the aspect ratio.
        first = np.asarray(actual)[0:max(1,y//12), :, :3].mean(axis=(0,1))
        last = np.asarray(actual)[-max(1,y//12):, :, :3].mean(axis=(0,1))
        check(first[0] > first[2]+80 and last[2] > last[0]+80, f"{tag} EXIF rotation")
    if record["setting"] in ("Lossless", "Same pixels"):
        check(actual.tobytes() == ref.tobytes(), f"{tag} incorrect lossless claim")
    return ref, actual, alpha_check, alpha_mae


def measure(sample, ref, actual):
    _, (w, h), (x, y, a, b) = FIXTURES[sample]
    original = qa.on_white(ref)
    encoded = qa.on_white(actual)
    full = qa.view(encoded, original.size)
    factor = min(1.0, 1080/max(w, h))
    small = round(w * factor), round(h * factor)
    score = qa.score(original, full)
    reduced = score if small == (w,h) else qa.score(
        qa.view(original, small), qa.view(encoded, small))
    check(math.isfinite(score) and math.isfinite(reduced), f"Metric failed on {sample}")
    grad, rmse = qa.edges(original, full, (x, y, x+a, y+b))
    chroma = ""
    if sample == "type":
        # Signed projection of saturation onto the original saturated stroke mask.
        def components(image):
            rgb = np.asarray(image, dtype=np.float32)[y:y+b, x:x+a]
            return rgb - rgb.mean(axis=-1, keepdims=True)
        src, copy = components(original), components(full)
        mask = np.max(np.abs(src),axis=-1)>50
        check(mask.sum() > 100, "Unusable stroke mask")
        chroma = round(float(np.sum(src[mask] * copy[mask])/np.sum(src[mask]**2)), 5)
    return dict(source_score=score, view_score=reduced, detail_gradient=grad,
                detail_error=rmse, text_chroma=chroma)


def audit(folder, inputs, cache):
    rows, refusals = [], []
    for sample in FIXTURES:
        base = folder/sample
        results, stops = read_csv(base/"results.csv"), read_csv(base/"errors.csv")
        check(sorted(int(row["kb"]) for row in results+stops) == list(LIMITS),
              f"Missing or duplicate outcome for {folder.name}/{sample}")
        for stop in stops:
            refusals.append(dict(build=folder.name, sample=sample, kb=int(stop["kb"]),
                                 reason=stop["error"]))
        outputs = set()
        for result in results:
            ref, actual, alpha, alpha_mae = verify(sample, result, folder, inputs)
            key = (sample, result["sha256"])
            if key not in cache:
                cache[key] = measure(sample, ref, actual)
            data = dict(result)
            data["path"] = Path(data["path"]).relative_to(ROOT).as_posix()
            data["sample"] = sample
            data["kb"] = int(data["kb"])
            data["open_fit_ms"] = round(float(data["open_ms"])+float(data["fit_ms"]), 2)
            data.update(cache[key], alpha_check=alpha, alpha_mae=alpha_mae)
            rows.append(data)
            if data["reuse"] == "false":
                outputs.add(Path(result["path"]).name)
        actual = {f.name for f in base.iterdir()} - {"results.csv", "errors.csv", "phases.csv"}
        check(actual == outputs, f"Unexpected export or staging file in {base}")
        print("Audited", folder.name, sample, flush=True)
    return rows, refusals


def compare(folder, stock, candidate):
    index = lambda rows: {(r["sample"], r["kb"]): r for r in rows}
    control, test = index(stock), index(candidate)
    crops = folder/"blind"
    crops.mkdir()
    pairs, key = [], []
    for sample, (source, _, box) in FIXTURES.items():
        for kb in LIMITS:
            pair = sample, kb
            if pair not in control or pair not in test:
                continue
            left, right = control[pair], test[pair]
            row = dict(sample=sample, kb=kb, identical=left["sha256"] == right["sha256"])
            for col in ("format", "bytes", "width", "height", "setting", "source_score",
                        "view_score", "detail_gradient", "detail_error", "text_chroma",
                        "open_fit_ms", "save_ms", "alpha_check", "alpha_mae", "sha256", "path"):
                row["v02_"+col], row["candidate_"+col] = left[col], right[col]
            for metric in ("source_score", "view_score", "open_fit_ms", "save_ms", "text_chroma"):
                a, b = left[metric], right[metric]
                row["delta_"+metric] = round(float(b)-float(a),5) if a != "" and b != "" else ""
            pairs.append(row)
            order = ["v02", "candidate"]
            if secrets.randbits(1):
                order.reverse()
            name = f"{sample}-{kb}.png"
            command = [DETAIL, crops/name, *map(str, box), source,
                       *[ROOT/row[version+"_path"] for version in order]]
            subprocess.run(command, cwd=ROOT, check=True, timeout=90,
                           creationflags=subprocess.CREATE_NO_WINDOW |
                           subprocess.BELOW_NORMAL_PRIORITY_CLASS)
            with Image.open(crops/name) as strip:
                strip.load()
                check(strip.size == (box[2]*3+16,box[3]), f"Invalid strip {name}")
            key.append(dict(file=name, left="source", middle=order[0], right=order[1],
                            x=box[0], y=box[1], width=box[2], height=box[3]))
    check(pairs, "No paired scores")
    write_csv(folder/"pairs.csv", pairs)
    write_csv(folder/"key.csv", key)
    regressions = [p for p in pairs if p["delta_source_score"] < 0 or p["delta_view_score"] < 0]
    write_csv(folder/"regressions.csv", regressions, list(pairs[0]))
    report = [f"# Holdout check for {folder.name}", "",
              f"{len(pairs)} pairs. {sum(p['identical'] for p in pairs)} byte-identical. "
              f"{len(regressions)} lower on at least one grid.", "",
              "Run the fresh candidate against the entire frozen suite before looking at scores. "
              "Each crop in blind/ shows the source, then two randomized versions. "
              "Record preferences before reading key.csv. A new run creates a fresh key.", "",
              "Scores use the same Pillow Lanczos grids and fast-ssim2 for both versions. "
              "The second grid has a 1,080 px maximum edge. Positive score deltas favor the candidate. "
              "The type crop also measures projection onto the original colored strokes. "
              "Timings are single observations per setting, including opening plus fitting, "
              "with saving separate. Use the repeated performance runs for timing decisions.", "",
              "## All negative score deltas", "",
              "| Case | KB | Source change | 1080 change |",
              "| --- | ---: | ---: | ---: |"]
    report.extend(f"| {p['sample']} | {p['kb']} | {p['delta_source_score']:+.4f} | "
                  f"{p['delta_view_score']:+.4f} |" for p in regressions)
    if not regressions:
        report.append("| None | | | |")
    (folder/"report.md").write_text("\n".join(report)+"\n", encoding="utf-8")
    print(report[2],flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("name", help="baseline, or a new report name")
    parser.add_argument("--candidate", type=Path, help="Release evaluator path")
    args = parser.parse_args()
    check(re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,55}", args.name), "Use a short run name")
    base = RUNS/"baseline"
    is_baseline = args.name == "baseline"
    check(is_baseline == (args.candidate is None), "Specify --candidate for every non-baseline run")
    check(qa.sha(STOCK) == STOCK_HASH, "Unexpected v0.2 evaluator")
    exe = STOCK if is_baseline else args.candidate.resolve(strict=True)
    inputs = manifest()
    if not is_baseline:
        control = json.loads((base/"manifest.json").read_text(encoding="utf-8"))
        check(inputs == control["inputs"], "Holdout source bytes changed")
    record = dict(exe=exe.name, evaluator_sha256=qa.sha(exe), inputs=inputs,
                  metric_sha256=qa.sha(qa.METRIC), detail_sha256=qa.sha(DETAIL),
                  pillow=PIL.__version__, numpy=np.__version__, limits_kb=LIMITS)
    folder = RUNS/args.name
    folder.mkdir()
    (folder/"manifest.json").write_text(json.dumps(record,indent=2)+"\n",encoding="utf-8")
    evaluate(folder, exe)
    check(qa.sha(exe)==record["evaluator_sha256"], "Evaluator changed during this run")
    # Re-score both histories together. Only identical output digests on a given
    # source can share scores, after independent decode and integrity checks.
    cache, stops = {}, []
    if not is_baseline:
        stock, refusals = audit(base, inputs, cache)
        frozen = read_csv(base/"scores.csv")
        def identities(items):
            return {(item["sample"], int(item["kb"]), item["sha256"]) for item in items}
        check(identities(stock) == identities(frozen), "The v0.2 holdout outputs changed")
        stops.extend(refusals)
        write_csv(folder/"v02.csv", stock)
    results, refusals = audit(folder, inputs, cache)
    stops.extend(refusals)
    write_csv(folder/"scores.csv", results)
    write_csv(folder/"refusals.csv", stops, ["build","sample","kb","reason"])
    if not is_baseline:
        compare(folder, stock, results)
    check(inputs == manifest(), "Source changed during evaluation")
    print("Saved", folder,flush=True)
    check(not stops, "Unexpected refusals. Inspect refusals.csv")


if __name__ == "__main__":
    main()
