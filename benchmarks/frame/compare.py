"""Pair two release builds on deterministic, full-panel Metal workloads."""
import argparse
import csv
import gzip
import math
import os
from pathlib import Path
import random
import shutil
from statistics import median
import subprocess
from tempfile import TemporaryDirectory

TIMES = ["callback_ms", "submit_ms", "gpu_ms", "end_to_end_ms"]
CPU = ["callback_cpu_ms", "submit_cpu_ms"]


def collect(args, work):
    rng = random.Random(args.seed)
    # Balance run order separately for each scene, then mix up the pairs.
    schedule = []
    for scene in args.scene:
        first = [i % 2 for i in range(args.pairs)]
        rng.shuffle(first)
        schedule.extend((scene, i, order) for i, order in enumerate(first))
    rng.shuffle(schedule)
    env = {k: v for k, v in os.environ.items() if not k.startswith("ASTRAL_EXPLORERS_")}
    env["ASTRAL_EXPLORERS_PROFILE"] = str(args.frames)
    fields = ["frame", *TIMES, "patches"]
    if args.cpu:
        env["ASTRAL_EXPLORERS_PROFILE_CPU"] = "1"
        fields.extend(CPU)
    mismatches = []
    with gzip.open(args.series, "xt", newline="") as f:
        data = csv.writer(f)
        data.writerow(["scene", "pair", "first", "build", *fields])
        for number, (scene, pair, first) in enumerate(schedule, 1):
            print(number, scene, pair, first, flush=True)
            patches = []
            for build in (first, 1 - first):
                env["ASTRAL_EXPLORERS_RECORD_FRAME"] = str(work / f"{build}.kfr")
                command = [args.compare[build], "--capture", work / f"{build}.png", *scene.split()]
                result = subprocess.run(command, stdout=subprocess.PIPE, text=True, env=env, check=True)
                rows = list(csv.DictReader(result.stdout.splitlines()))
                if len(rows) != args.frames:
                    raise ValueError("incomplete profile")
                if args.cpu and not all(k in rows[0] for k in CPU):
                    raise ValueError("both executables must support ASTRAL_EXPLORERS_PROFILE_CPU")
                patches.append([row["patches"] for row in rows])
                for i, row in enumerate(rows):
                    if int(row["frame"]) != i or row["in_flight"] != "1":
                        raise ValueError("expected sequential offscreen frames")
                    data.writerow([scene, pair, first, build, *(row[k] for k in fields)])
            if patches[0] != patches[1]:
                raise ValueError("patch counts differ")
            if (work / "0.kfr").read_bytes() != (work / "1.kfr").read_bytes():
                raise ValueError(f"final render records differ for {scene} pair {pair}")
            # Preserve both images for pixel inspection even if only the
            # encoder output differs. Finish the randomized schedule first.
            if (work / "0.png").read_bytes() != (work / "1.png").read_bytes():
                mismatch = args.series.with_name(f"{args.series.name}.{number}")
                mismatch.mkdir()
                for build in (0, 1):
                    shutil.copy(work / f"{build}.png", mismatch)
                shutil.copy(work / "0.kfr", mismatch)
                mismatches.append(str(mismatch))
            f.flush()
    return mismatches


def percentile(ordered, p):
    return ordered[math.ceil(len(ordered) * p / 100) - 1]


def report(series):
    scenes = {}
    with gzip.open(series, "rt", newline="") as f:
        rows = csv.DictReader(f)
        fields = rows.fieldnames or []
        if any(k in fields for k in CPU) and not all(k in fields for k in CPU):
            raise ValueError("incomplete thread CPU columns")
        times = TIMES + [k for k in CPU if k in fields]
        for row in rows:
            pairs = scenes.setdefault(row["scene"], {})
            samples = pairs.setdefault(int(row["pair"]), [[], []])[int(row["build"])]
            if int(row["frame"]) != len(samples):
                raise ValueError("missing or repeated frame")
            values = [float(row[name] or "nan") for name in times]
            if any(not math.isfinite(t) or t < 0 for t in values):
                raise ValueError("invalid frame time")
            samples.append(values)
    for scene, pairs in sorted(scenes.items()):
        sizes = {len(run) for pair in pairs.values() for run in pair}
        if len(sizes) != 1 or 0 in sizes:
            raise ValueError("unpaired or incomplete data")
        print(scene, len(pairs), "pairs of", sizes.pop(), "frames per build")
        for i, name in enumerate(times):
            blocks = [[sorted(frame[i] for frame in run) for run in pair] for pair in pairs.values()]
            for build in (0, 1):
                pooled = sorted(t for pair in blocks for t in pair[build])
                print(name, build, "p50/p95/p99/max",
                      *(f"{percentile(pooled, p):.3f}" for p in (50, 95, 99, 100)))
            if name in ("callback_ms", "end_to_end_ms"):
                for p in (95, 99):
                    # Resample whole paired processes. Adjacent frames are correlated.
                    ratios = [100 * (percentile(b, p) / percentile(a, p) - 1) for a, b in blocks]
                    rng = random.Random(733)
                    boot = sorted(median(rng.choices(ratios, k=len(ratios))) for _ in range(10_000))
                    print(f"  median paired p{p} change {median(ratios):+.2f}%"
                          f"  95% CI [{percentile(boot, 2.5):+.2f}, {percentile(boot, 97.5):+.2f}]%")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("series", type=Path, help="gzip CSV to summarize or create")
    parser.add_argument("--compare", nargs=2, type=Path, metavar=("BEFORE", "AFTER"))
    parser.add_argument("--scene", action="append", help="quoted capture arguments, repeatable")
    parser.add_argument("--frames", type=int, default=360)
    parser.add_argument("--pairs", type=int, default=30)
    parser.add_argument("--seed", type=int, default=481)
    parser.add_argument("--cpu", action="store_true", help="also sample render-thread CPU time on both builds")
    args = parser.parse_args()
    mismatches = []
    if args.compare:
        if not args.scene or len(args.scene) != len(set(args.scene)) or args.pairs < 1:
            parser.error("specify distinct scenes and a positive number of pairs")
        if not 1 <= args.frames <= 36_000:
            parser.error("specify 1 to 36000 frames")
        with TemporaryDirectory(dir=args.series.parent) as directory:
            mismatches = collect(args, Path(directory))
    report(args.series)
    if mismatches:
        raise SystemExit("Inspect different PNGs for identical render records in " + ", ".join(mismatches))
