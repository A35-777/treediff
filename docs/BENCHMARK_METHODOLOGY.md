# Benchmark Methodology

## Hardware & OS Environment
Every measurement reported in `benches/results/` captures the exact hardware, OS, compiler, and tool versions at execution time via `benches/runner.py`.

## Competitors & Versions
- **Treediff**: `target/release/treediff.exe` (Rust `1.100.1`, `x86_64-pc-windows-gnu`, `-O3`, thin LTO)
- **Difftastic**: `0.72.0` (`difft --color=never --display=inline`)
- **Diffmantic**: `0.18.0` (`diffm --no-color`)
- **Diffsitter**: `0.9.0` (`diffsitter --renderer=unified` / default)
- **GumTree**: `4.1.0` (`gumtree textdiff`, Adoptium JRE 21)

## Metrics Measured
1. **Latency**: Cold-start wall-clock latency (`p50`, `p95`, `p99`, `mean`) across multiple warmup + measured iterations using `time.perf_counter_ns()`.
2. **Throughput**: Total source bytes processed per second (`MB/s`).
3. **Peak Memory**: Exact OS-level process-tree peak memory (`PeakJobMemoryUsed` / `PeakProcessMemoryUsed`) via Win32 Job Objects (`QueryInformationJobObject`) so child JVM/subprocesses are captured accurately.
4. **Structural Quality (Ground-Truth Suite)**:
   - Move detection precision and recall
   - Symbol rename detection precision and recall
   - Malformed-input survival (non-crash, non-hang, localized diff)
   - Lossless byte-reconstruction verification (`verify_reconstruction`)
5. **Scalability**: Latency and memory scaling from 100 lines to 15,000+ lines.

## Fairness Rules
- All tools run with default settings (and optional documented tuned runs where applicable).
- Timeouts (e.g. 15s per pair) are recorded explicitly as `TIMEOUT`, never dropped silently.
- Failures, crashes, or text-diff fallbacks are recorded honestly.
- No synthetic edits to competitor outputs or fabricated estimates.
