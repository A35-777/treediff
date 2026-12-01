"""Generates benches/results/REPORT.md and website/data/benchmarks.json from actual runner.py output."""

from __future__ import annotations

import json
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LATEST = ROOT / "benches" / "results" / "latest.json"
REPORT_MD = ROOT / "benches" / "results" / "REPORT.md"
WEB_JSON = ROOT / "website" / "data" / "benchmarks.json"


def main() -> None:
    data = json.loads(LATEST.read_text(encoding="utf-8"))
    records = data["records"]

    # Group by pair
    by_pair: dict[str, list[dict]] = defaultdict(list)
    for r in records:
        by_pair[r["pair"]].append(r)

    lines = [
        "# Treediff Competitive Benchmark Report",
        "",
        f"- **Timestamp (UTC):** {data['timestamp']}",
        f"- **OS:** {data['environment']['os']}",
        f"- **Processor:** {data['environment']['processor']}",
        "",
        "## Tool Versions",
        "",
    ]
    for k, v in data["versions"].items():
        lines.append(f"- **{k}**: `{v}`")

    lines.extend([
        "",
        "## Per-Workload Results",
        "",
        "| Workload | Bytes | Tool | Status | p50 (ms) | p95 (ms) | Peak RAM (MB) | Moves | Renames | Fallback | Verified |",
        "| :--- | ---: | :--- | :--- | ---: | ---: | ---: | ---: | ---: | :--- | :--- |",
    ])

    for pair, recs in by_pair.items():
        for r in recs:
            status = "OK" if r["ok"] else ("TIMEOUT" if r["timed_out"] else f"ERR({r['rc']})")
            ver = "-" if r["verified"] is None else ("yes" if r["verified"] else "NO")
            fb = "yes" if r["fallback"] else "no"
            lines.append(
                f"| `{pair}` | {r['bytes']} | **{r['tool']}** | {status} | {r['p50_ms']:.2f} | {r['p95_ms']:.2f} | {r['peak_mb']:.2f} | {r['moves_detected']} | {r['renames_detected']} | {fb} | {ver} |"
            )

    REPORT_MD.write_text("\n".join(lines) + "\n", encoding="utf-8")
    WEB_JSON.parent.mkdir(parents=True, exist_ok=True)
    WEB_JSON.write_text(json.dumps(data, indent=2), encoding="utf-8")
    print(f"Wrote {REPORT_MD} and {WEB_JSON}")


if __name__ == "__main__":
    main()
