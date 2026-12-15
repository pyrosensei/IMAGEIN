"""Summarize paired 0.3 QA runs without publishing fixture paths or files.

python -B tools/qa/report_backend.py .lab/v03/checkpoint NEW_FOLDER --art checkpoint --text locked-02
The run layout is documented in docs/ENGINE-0.3.md. No encodes or rescoring.
"""
import argparse
import csv
import json
from pathlib import Path


def rows(path):
    with path.open(encoding="utf-8-sig", newline="") as f:
        return list(csv.DictReader(f))


def write(path, records):
    with path.open("x", encoding="utf-8", newline="") as f:
        table = csv.DictWriter(f, fieldnames=records[0], lineterminator="\n")
        table.writeheader()
        table.writerows(records)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def pairs(root, art, text):
    primary = root / "verified"
    pin = json.loads((primary / "hashes.json").read_text())
    base = rows(primary / "quality.csv")
    require(len(base) == 79, "Expected the 69 accepted cases and 10 additional photos")
    for row in base:
        yield dict(series="matrix", **row)
    for group, folder, count in [
        ("development", root.parent / "holdouts" / art, 30),
        ("fresh", root.parent / "text-holdout" / text, 3),
    ]:
        meta = json.loads((folder / "manifest.json").read_text())
        code = meta.get("evaluator_sha256") or meta["sha256"]["candidate"]
        require(pin["candidate"] == code, f"{folder} uses a different build")
        inputs = rows(folder / "pairs.csv")
        require(len(inputs) == count, f"Incomplete {folder}")
        for row in inputs:
            out = dict(series=group, sample=row["sample"], kb=row["kb"],
                       requested="auto", identical=row["identical"])
            for version, alias in [("v02", "old"), ("candidate", "new")]:
                for name in ["format", "bytes", "width", "height", "setting", "sha256"]:
                    out[f"{alias}_{name}"] = row[f"{version}_{name}"]
                for metric, label in [("source_score", "full"), ("view_score", "view"),
                                      ("detail_gradient", "gradient"), ("detail_error", "grad_rmse")]:
                    out[f"{alias}_{label}"] = row[f"{version}_{metric}"]
            out.update(delta_full=row["delta_source_score"], delta_view=row["delta_view_score"])
            yield out


def report(root, out, art, text):
    data = list(pairs(root, art, text))
    require(len({(r["series"], r["sample"], r["kb"], r["requested"]) for r in data})
            == len(data), "Duplicate result")
    for r in data:
        for prefix in ("old", "new"):
            require(0 < int(r[prefix + "_bytes"]) < int(r["kb"]) * 1000, "Size violation")
        for metric in ("full", "view"):
            delta = float(r["new_" + metric]) - float(r["old_" + metric])
            require(abs(delta - float(r["delta_" + metric])) < 0.00015, "Score mismatch")
        require((r["old_sha256"] == r["new_sha256"]) == (r["identical"] == "True"),
                "Inconsistent equality flag")
    performance = []
    for run in ["verified-bench", "verified-art"]:
        records = rows(root / run / "medians.csv")
        raw = rows(root / run / "raw.csv")
        for r in records:
            matches = [a for a in raw if (a["case"], a["build"]) == (r["case"], r["build"])]
            require(len(matches) == 5 and all(a["sha256"] == r["sha256"] for a in matches),
                    f"Verify the five repeats for {r['case']}")
            performance.append({k: v for k, v in r.items() if k not in {"path", "run"}})
    sessions = rows(root / "verified-lifecycle" / "medians.csv")
    out.mkdir(parents=True)
    write(out / "backend-0.3.csv", data)
    write(out / "backend-0.3-cost.csv", performance)
    write(out / "backend-0.3-session.csv", sessions)
    for name in ("matrix", "development", "fresh"):
        group = [r for r in data if r["series"] == name]
        same = sum(r["identical"] == "True" for r in group)
        worse = sum(min(float(r["delta_full"]), float(r["delta_view"])) < 0 for r in group)
        print(name, len(group), "pairs,", same, "byte-identical,", worse, "lower on either grid")
    print(len(performance), "process medians and", len(sessions), "session measurements")


if __name__ == "__main__":
    args = argparse.ArgumentParser(description=__doc__)
    args.add_argument("root", type=Path)
    args.add_argument("out", type=Path)
    args.add_argument("--art", required=True, help="Run name passed to holdouts.py")
    args.add_argument("--text", required=True, help="Run name passed to text_holdout.py")
    report(**vars(args.parse_args()))
