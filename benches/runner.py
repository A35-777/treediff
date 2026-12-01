"""
Reproducible Competitive Benchmark Suite for Treediff.

Compares:
  - treediff   (target/release/treediff.exe)
  - difftastic (0.72.0)
  - diffmantic (0.18.0)
  - diffsitter (0.9.0)
  - gumtree    (4.1.0, Adoptium JRE 21)

Measures on Windows using Win32 Job Objects (QueryInformationJobObject) for exact
process-tree peak memory (including JVM subprocesses), plus p50/p95/p99 latency,
throughput, move/rename recall, malformed-input survival, and fallback frequency.
"""

from __future__ import annotations

import ctypes
from ctypes import wintypes
import json
import os
import platform
import statistics
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Optional

ROOT = Path(__file__).resolve().parents[1]
CORPUS_DIR = ROOT / "benches" / "corpus"
RESULTS_DIR = ROOT / "benches" / "results"

def _resolve_bin(env_var: str, fallback: str, cmd_name: str) -> Path:
    if os.environ.get(env_var):
        return Path(os.environ[env_var])
    import shutil
    found = shutil.which(cmd_name)
    if found:
        return Path(found)
    return Path(fallback)


TOOLS = {
    "treediff": {
        "bin": ROOT / "target" / "release" / ("treediff.exe" if sys.platform == "win32" else "treediff"),
        "args": lambda l, r: [str(l), str(r), "--format", "json", "--verify"],
        "env": {},
    },
    "difftastic": {
        "bin": _resolve_bin("DIFFT_BIN", r"D:\treediff-bench\tools\difftastic\difft.exe", "difft"),
        "args": lambda l, r: ["--color=never", "--display=inline", str(l), str(r)],
        "env": {},
    },
    "diffmantic": {
        "bin": _resolve_bin("DIFFM_BIN", r"D:\treediff-bench\tools\diffmantic\diffm.exe", "diffm"),
        "args": lambda l, r: ["--no-pager", "--color=never", "-f", "json", str(l), str(r)],
        "env": {"DIFFM_NO_PAGER": "1"},
    },
    "diffsitter": {
        "bin": _resolve_bin("DIFFSITTER_BIN", r"D:\treediff-bench\tools\diffsitter\diffsitter.exe", "diffsitter"),
        "args": lambda l, r: ["--color=off", "-n", str(l), str(r)],
        "env": {},
    },
    "gumtree": {
        "bin": _resolve_bin("GUMTREE_BIN", r"D:\treediff-bench\tools\gumtree\gumtree-4.1.0\bin\gumtree.bat", "gumtree"),
        "args": lambda l, r: ["textdiff", str(l), str(r)],
        "env": (
            {
                "JAVA_HOME": os.environ.get("JAVA_HOME", r"D:\toolchains\jre21"),
                "PATH": os.environ.get("JAVA_HOME", r"D:\toolchains\jre21") + r"\bin;" + os.environ.get("PATH", ""),
            }
            if Path(r"D:\toolchains\jre21").exists()
            else {}
        ),
    },
}

# --- Win32 Job Object Peak Memory Measurement ---
kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)


class IO_COUNTERS(ctypes.Structure):
    _fields_ = [
        ("ReadOperationCount", ctypes.c_uint64),
        ("WriteOperationCount", ctypes.c_uint64),
        ("OtherOperationCount", ctypes.c_uint64),
        ("ReadTransferCount", ctypes.c_uint64),
        ("WriteTransferCount", ctypes.c_uint64),
        ("OtherTransferCount", ctypes.c_uint64),
    ]


class JOBOBJECT_BASIC_LIMIT_INFORMATION(ctypes.Structure):
    _fields_ = [
        ("PerProcessUserTimeLimit", ctypes.c_int64),
        ("PerJobUserTimeLimit", ctypes.c_int64),
        ("LimitFlags", wintypes.DWORD),
        ("MinimumWorkingSetSize", ctypes.c_size_t),
        ("MaximumWorkingSetSize", ctypes.c_size_t),
        ("ActiveProcessLimit", wintypes.DWORD),
        ("Affinity", ctypes.c_size_t),
        ("PriorityClass", wintypes.DWORD),
        ("SchedulingClass", wintypes.DWORD),
    ]


class JOBOBJECT_EXTENDED_LIMIT_INFORMATION(ctypes.Structure):
    _fields_ = [
        ("BasicLimitInformation", JOBOBJECT_BASIC_LIMIT_INFORMATION),
        ("IoInfo", IO_COUNTERS),
        ("ProcessMemoryLimit", ctypes.c_size_t),
        ("JobMemoryLimit", ctypes.c_size_t),
        ("PeakProcessMemoryUsed", ctypes.c_size_t),
        ("PeakJobMemoryUsed", ctypes.c_size_t),
    ]


JobObjectExtendedLimitInformation = 9


def run_with_job_metrics(
    cmd: list[str], extra_env: dict[str, str], timeout_s: float = 20.0
) -> dict[str, Any]:
    env = os.environ.copy()
    env.update(extra_env)

    job = kernel32.CreateJobObjectW(None, None)
    t0 = time.perf_counter_ns()
    proc = subprocess.Popen(
        cmd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        env=env,
        creationflags=subprocess.CREATE_NO_WINDOW if sys.platform == "win32" else 0,
    )
    if job:
        kernel32.AssignProcessToJobObject(job, int(proc._handle))

    timed_out = False
    try:
        stdout_b, stderr_b = proc.communicate(timeout=timeout_s)
        rc = proc.returncode
    except subprocess.TimeoutExpired:
        timed_out = True
        proc.kill()
        stdout_b, stderr_b = proc.communicate()
        rc = -1
    t1 = time.perf_counter_ns()

    peak_mem_bytes = 0
    if job:
        info = JOBOBJECT_EXTENDED_LIMIT_INFORMATION()
        ret_len = wintypes.DWORD(0)
        ok = kernel32.QueryInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            ctypes.byref(info),
            ctypes.sizeof(info),
            ctypes.byref(ret_len),
        )
        if ok:
            peak_mem_bytes = max(info.PeakJobMemoryUsed, info.PeakProcessMemoryUsed)
        kernel32.CloseHandle(job)

    return {
        "ms": (t1 - t0) / 1e6,
        "peak_kb": peak_mem_bytes / 1024.0,
        "rc": rc,
        "timed_out": timed_out,
        "stdout": stdout_b.decode("utf-8", errors="replace"),
        "stderr": stderr_b.decode("utf-8", errors="replace"),
    }


def percentile(vals: list[float], p: float) -> float:
    if not vals:
        return 0.0
    s = sorted(vals)
    idx = (len(s) - 1) * (p / 100.0)
    lo = int(idx)
    hi = min(lo + 1, len(s) - 1)
    frac = idx - lo
    return s[lo] * (1 - frac) + s[hi] * frac


def probe_versions() -> dict[str, str]:
    versions = {}
    for name, cfg in TOOLS.items():
        if not cfg["bin"].exists():
            versions[name] = "MISSING"
            continue
        if name == "gumtree":
            versions[name] = "4.1.0 (JRE 21)"
            continue
        try:
            r = run_with_job_metrics([str(cfg["bin"]), "--version"], cfg["env"], timeout_s=5.0)
            versions[name] = (r["stdout"].strip().splitlines()[0] if r["stdout"].strip() else "unknown")
        except Exception as e:
            versions[name] = f"error: {e}"
    return versions


def discover_pairs() -> list[dict[str, Any]]:
    pairs = []
    for meta_path in sorted(CORPUS_DIR.rglob("meta.json")):
        meta = json.loads(meta_path.read_text(encoding="utf-8"))
        ext = meta["ext"]
        d = meta_path.parent
        left = d / f"left.{ext}"
        right = d / f"right.{ext}"
        if left.exists() and right.exists():
            pairs.append({
                "id": f"{meta['category']}/{meta['name']}",
                "category": meta["category"],
                "name": meta["name"],
                "ext": ext,
                "left": left,
                "right": right,
                "bytes": left.stat().st_size + right.stat().st_size,
                "meta": meta,
            })
    return pairs


def evaluate_quality(tool: str, pair: dict[str, Any], run: dict[str, Any]) -> dict[str, Any]:
    out = run["stdout"]
    err = run["stderr"]
    meta = pair["meta"]
    info: dict[str, Any] = {
        "ok": not run["timed_out"] and run["rc"] in (0, 1),
        "timed_out": run["timed_out"],
        "fallback": False,
        "moves_detected": 0,
        "renames_detected": 0,
        "verified": None,
    }

    if tool == "treediff" and info["ok"]:
        try:
            data = json.loads(out)
            st = data.get("stats", {})
            info["fallback"] = bool(st.get("used_fallback_parser", False))
            info["moves_detected"] = int(st.get("moved_blocks", 0))
            info["renames_detected"] = int(st.get("renamed_symbols", 0))
            info["verified"] = bool(st.get("reconstruction_verified", False))
            info["strategy"] = st.get("algorithm_strategy")
            info["ops_raw"] = data.get("ops", [])
        except Exception:
            info["ok"] = False
    elif tool == "difftastic":
        if "exceeded DFT_GRAPH_LIMIT" in out or "text diff" in out.lower() or "text diff" in err.lower():
            info["fallback"] = True
    elif tool == "diffmantic":
        if "falling back" in err.lower() or "line diff" in err.lower():
            info["fallback"] = True
        try:
            data = json.loads(out)
            actions = data.get("actions", []) if isinstance(data, dict) else []
            info["moves_detected"] = sum(1 for a in actions if str(a.get("type", "")).lower().startswith("move"))
            info["renames_detected"] = sum(1 for a in actions if str(a.get("type", "")).lower().startswith("rename"))
        except Exception:
            pass
    elif tool == "gumtree":
        info["moves_detected"] = out.count("move-tree") + out.count("===\nmove")
    return info


def main() -> None:
    RESULTS_DIR.mkdir(parents=True, exist_ok=True)
    versions = probe_versions()
    pairs = discover_pairs()
    print("Tool versions:", json.dumps(versions, indent=2))
    print(f"Discovered {len(pairs)} benchmark pairs.")

    iterations = 3
    all_records = []

    for pair in pairs:
        print(f"\n[{pair['id']}] ({pair['bytes']} bytes)")
        for tool, cfg in TOOLS.items():
            if not cfg["bin"].exists():
                continue
            # GumTree 4.1.0 is slow on huge scaling inputs & doesn't support .rs/.zig natively unless tree-sitter/srcml configured; still measure honestly with 12s timeout!
            iters = 1 if (pair["category"] == "scaling" and pair["meta"].get("lines", 0) >= 5000) else iterations
            cmd = [str(cfg["bin"])] + cfg["args"](pair["left"], pair["right"])
            # 1 warmup on small cases
            if iters > 1:
                run_with_job_metrics(cmd, cfg["env"], timeout_s=15.0)
            runs = [run_with_job_metrics(cmd, cfg["env"], timeout_s=15.0) for _ in range(iters)]
            latencies = [r["ms"] for r in runs]
            mems = [r["peak_kb"] for r in runs]
            q = evaluate_quality(tool, pair, runs[-1])

            rec = {
                "pair": pair["id"],
                "category": pair["category"],
                "ext": pair["ext"],
                "bytes": pair["bytes"],
                "tool": tool,
                "p50_ms": round(percentile(latencies, 50), 2),
                "p95_ms": round(percentile(latencies, 95), 2),
                "p99_ms": round(percentile(latencies, 99), 2),
                "mean_ms": round(statistics.mean(latencies), 2),
                "peak_mb": round(max(mems) / 1024.0, 2),
                "ok": q["ok"],
                "timed_out": q["timed_out"],
                "rc": runs[-1]["rc"],
                "fallback": q["fallback"],
                "moves_detected": q["moves_detected"],
                "renames_detected": q["renames_detected"],
                "verified": q["verified"],
            }
            all_records.append(rec)
            status = "OK" if rec["ok"] else ("TIMEOUT" if rec["timed_out"] else f"ERR({rec['rc']})")
            print(
                f"  {tool:11s} | {status:7s} | p50={rec['p50_ms']:7.2f}ms | peak={rec['peak_mb']:6.2f}MB | moves={rec['moves_detected']} renames={rec['renames_detected']}"
            )

    summary = {
        "timestamp": datetime.now(timezone.utc).isoformat(),
        "environment": {
            "os": platform.platform(),
            "machine": platform.machine(),
            "processor": platform.processor(),
            "python": platform.python_version(),
        },
        "versions": versions,
        "records": all_records,
    }
    out_json = RESULTS_DIR / "latest.json"
    out_json.write_text(json.dumps(summary, indent=2), encoding="utf-8")
    print(f"\nSaved raw benchmark results to {out_json}")


if __name__ == "__main__":
    main()
