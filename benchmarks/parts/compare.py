"""Pair prebuilt and runtime part catalogues in fresh release processes."""

import argparse
import csv
import math
import os
from pathlib import Path
from random import Random
from statistics import median
import subprocess
from time import perf_counter_ns


STARTUP = ("process_ns", "init_ns", "ready_ns")
WARM = ("scan_ns", "assembly_ns", "setup_ns", "tick_ns")


def sample(binary, env, phase):
    command = [binary, "--startup-only"] if phase == "startup" else [binary]
    start = perf_counter_ns()
    output = subprocess.check_output(command, env=env)
    elapsed = perf_counter_ns() - start

    fields = output.decode().split()
    row = dict(field.split("=", 1) for field in fields)
    expected = {"n", "fingerprint", "init_ns", "ready_ns"}
    if phase == "warm":
        expected.update(WARM)
    if len(fields) != len(expected) or row.keys() != expected:
        raise ValueError(f"unexpected output from {binary}: {output!r}")
    for key in expected - {"n", "fingerprint"}:
        value = float(row[key])
        if not math.isfinite(value) or value < 0:
            raise ValueError(f"invalid timing from {binary}: {key}={value}")
    if phase == "startup":
        row["process_ns"] = elapsed
    return row


def collect(args):
    rng = Random(481)
    prebuilt = {"stock": args.prebuilt_stock, "extra": args.prebuilt_extra}
    # Balance which build runs first per catalogue, then interleave the blocks.
    schedule = [(catalogue, i) for catalogue in prebuilt for i in range(args.blocks)]
    rng.shuffle(schedule)
    identities = {}
    samples = {}
    with args.output.open("x", newline="") as stream:
        writer = csv.DictWriter(stream, lineterminator="\n", fieldnames=[
            "catalogue", "block", "phase", "order", "mode", "n", "fingerprint", *STARTUP, *WARM
        ])
        writer.writeheader()
        for catalogue, block in schedule:
            env = os.environ.copy()
            env.pop("ASTRAL_KSP_PARTS", None)
            env.pop("ASTRAL_STOCK_PARTS", None)
            if catalogue == "extra":
                env["ASTRAL_KSP_PARTS"] = str(args.extra_manifest)
            builds = [("prebuilt", prebuilt[catalogue]), ("dynamic", args.dynamic)]
            if block % 2:
                builds.reverse()
            phases = [("startup", STARTUP), ("warm", WARM)]
            rng.shuffle(phases)
            for phase, metrics in phases:
                pair = {}
                for order, (mode, binary) in enumerate(builds, 1):
                    row = sample(binary, env, phase)
                    identity = int(row["n"]), int(row["fingerprint"])
                    expected = identities.setdefault(catalogue, identity)
                    if identity != expected:
                        raise ValueError(f"{catalogue} block {block} {mode} {phase}: "
                                         f"expected (n, fingerprint) {expected}, got {identity}")
                    writer.writerow(dict(catalogue=catalogue, block=block, phase=phase,
                                         order=order, mode=mode, **row))
                    pair[mode] = row
                for metric in metrics:
                    values = float(pair["prebuilt"][metric]), float(pair["dynamic"][metric])
                    samples.setdefault((catalogue, metric), []).append(values)
            stream.flush()
    return samples


def report(samples):
    rng = Random(733)
    print("catalogue metric pairs prebuilt_median prebuilt_p95 dynamic_median dynamic_p95 "
          "paired_median_delta delta_ci_low delta_ci_high")
    for catalogue in ("stock", "extra"):
        for metric in (*STARTUP, *WARM):
            pairs = samples[catalogue, metric]
            n = len(pairs)
            p95 = math.ceil(0.95 * n) - 1
            a, b = map(sorted, zip(*pairs))
            # Resample whole paired differences, with dynamic minus prebuilt in ns.
            delta = [after - before for before, after in pairs]
            boot = sorted(median(rng.choices(delta, k=n)) for _ in range(10_000))
            stats = median(a), a[p95], median(b), b[p95], median(delta), boot[249], boot[9749]
            print(catalogue, metric, n, *(f"{value:.3f}" for value in stats))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("prebuilt_stock", "prebuilt_extra", "dynamic", "extra_manifest", "output"):
        parser.add_argument(name, type=Path, metavar=name.upper())
    parser.add_argument("--blocks", type=int, default=30, help="paired blocks per catalogue")
    args = parser.parse_args()
    if args.blocks < 1:
        parser.error("--blocks must be positive")
    for key in ("prebuilt_stock", "prebuilt_extra", "dynamic", "extra_manifest"):
        setattr(args, key, getattr(args, key).resolve(strict=True))
    report(collect(args))
