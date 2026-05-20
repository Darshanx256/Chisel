#!/usr/bin/env python3
import argparse
import json
import subprocess
from pathlib import Path


def sh(cmd):
    p = subprocess.run(cmd, capture_output=True, text=True)
    if p.returncode != 0:
        raise RuntimeError(f"command failed: {' '.join(cmd)}\n{p.stderr}")
    return p.stdout.strip()


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--bin", default="./target/release/chisel")
    ap.add_argument("--inputs", nargs="+", required=True)
    ap.add_argument("--out", default="benchmark_results.json")
    args = ap.parse_args()

    results = []
    for inp in args.inputs:
        in_path = Path(inp)
        out_csl = Path("/tmp") / f"{in_path.stem}.csl"
        sh([args.bin, "encode", str(in_path), "-o", str(out_csl)])
        png_size = in_path.stat().st_size
        csl_size = out_csl.stat().st_size
        results.append(
            {
                "input": str(in_path),
                "png_bytes": png_size,
                "csl_bytes": csl_size,
                "csl_vs_png_pct": round(csl_size / png_size * 100.0, 2),
            }
        )

    Path(args.out).write_text(json.dumps(results, indent=2))
    print(json.dumps(results, indent=2))


if __name__ == "__main__":
    main()
