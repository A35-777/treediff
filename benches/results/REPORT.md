# Treediff Competitive Benchmark Report

- **Timestamp (UTC):** 2026-12-01T14:31:49.916178+00:00
- **OS:** Windows-10-10.0.19045-SP0
- **Processor:** AMD64 Family 21 Model 101 Stepping 1, AuthenticAMD

## Tool Versions

- **treediff**: `treediff 0.1.0`
- **difftastic**: `Difftastic 0.72.0`
- **diffmantic**: `diffm version 0.18.0`
- **diffsitter**: `diffsitter 0.9.0`
- **gumtree**: `4.1.0 (JRE 21)`

## Per-Workload Results

| Workload | Bytes | Tool | Status | p50 (ms) | p95 (ms) | Peak RAM (MB) | Moves | Renames | Fallback | Verified |
| :--- | ---: | :--- | :--- | ---: | ---: | ---: | ---: | ---: | :--- | :--- |
| `ground_truth/01_rust_move_reorder` | 904 | **treediff** | OK | 101.48 | 118.42 | 7.16 | 1 | 0 | no | yes |
| `ground_truth/01_rust_move_reorder` | 904 | **difftastic** | OK | 723.57 | 792.13 | 11.15 | 0 | 0 | no | - |
| `ground_truth/01_rust_move_reorder` | 904 | **diffmantic** | OK | 611.62 | 2136.94 | 20.32 | 0 | 0 | no | - |
| `ground_truth/01_rust_move_reorder` | 904 | **diffsitter** | OK | 147.20 | 161.71 | 10.84 | 0 | 0 | no | - |
| `ground_truth/01_rust_move_reorder` | 904 | **gumtree** | OK | 3304.06 | 4621.52 | 212.17 | 2 | 0 | no | - |
| `ground_truth/02_python_rename_refactor` | 456 | **treediff** | OK | 250.16 | 261.47 | 7.08 | 0 | 5 | no | yes |
| `ground_truth/02_python_rename_refactor` | 456 | **difftastic** | OK | 953.07 | 1296.93 | 10.48 | 0 | 0 | no | - |
| `ground_truth/02_python_rename_refactor` | 456 | **diffmantic** | OK | 532.50 | 597.71 | 20.17 | 0 | 0 | no | - |
| `ground_truth/02_python_rename_refactor` | 456 | **diffsitter** | OK | 246.80 | 276.28 | 10.73 | 0 | 0 | no | - |
| `ground_truth/02_python_rename_refactor` | 456 | **gumtree** | OK | 6789.21 | 6915.68 | 211.50 | 0 | 0 | no | - |
| `ground_truth/03_go_duplicate_disambig` | 517 | **treediff** | OK | 387.98 | 404.49 | 7.04 | 0 | 0 | no | yes |
| `ground_truth/03_go_duplicate_disambig` | 517 | **difftastic** | OK | 1035.14 | 1060.87 | 10.49 | 0 | 0 | no | - |
| `ground_truth/03_go_duplicate_disambig` | 517 | **diffmantic** | OK | 522.77 | 751.20 | 20.00 | 0 | 0 | no | - |
| `ground_truth/03_go_duplicate_disambig` | 517 | **diffsitter** | OK | 244.21 | 251.75 | 10.70 | 0 | 0 | no | - |
| `ground_truth/03_go_duplicate_disambig` | 517 | **gumtree** | OK | 3166.18 | 3354.01 | 211.05 | 0 | 0 | no | - |
| `ground_truth/04_ts_method_move_edit` | 569 | **treediff** | OK | 154.78 | 212.45 | 7.12 | 1 | 0 | no | yes |
| `ground_truth/04_ts_method_move_edit` | 569 | **difftastic** | OK | 386.96 | 389.90 | 10.57 | 0 | 0 | no | - |
| `ground_truth/04_ts_method_move_edit` | 569 | **diffmantic** | OK | 183.01 | 186.18 | 20.06 | 0 | 0 | no | - |
| `ground_truth/04_ts_method_move_edit` | 569 | **diffsitter** | OK | 118.64 | 123.00 | 10.77 | 0 | 0 | no | - |
| `ground_truth/04_ts_method_move_edit` | 569 | **gumtree** | OK | 2414.92 | 2674.33 | 212.86 | 2 | 0 | no | - |
| `malformed/05_rust_syntax_error` | 344 | **treediff** | OK | 102.84 | 130.51 | 7.11 | 0 | 0 | no | yes |
| `malformed/05_rust_syntax_error` | 344 | **difftastic** | OK | 434.86 | 464.14 | 11.18 | 0 | 0 | no | - |
| `malformed/05_rust_syntax_error` | 344 | **diffmantic** | OK | 315.32 | 356.50 | 20.39 | 0 | 0 | no | - |
| `malformed/05_rust_syntax_error` | 344 | **diffsitter** | OK | 169.86 | 212.14 | 10.70 | 0 | 0 | no | - |
| `malformed/05_rust_syntax_error` | 344 | **gumtree** | OK | 2484.93 | 2608.71 | 212.05 | 0 | 0 | no | - |
| `real_repos/ripgrep_0_crates_printer_src_standard_rs` | 282409 | **treediff** | OK | 256.50 | 284.24 | 26.28 | 0 | 0 | no | yes |
| `real_repos/ripgrep_0_crates_printer_src_standard_rs` | 282409 | **difftastic** | OK | 1450.04 | 1457.56 | 45.79 | 0 | 0 | no | - |
| `real_repos/ripgrep_0_crates_printer_src_standard_rs` | 282409 | **diffmantic** | OK | 842.94 | 866.68 | 53.48 | 0 | 0 | no | - |
| `real_repos/ripgrep_0_crates_printer_src_standard_rs` | 282409 | **diffsitter** | OK | 583.01 | 649.51 | 50.85 | 0 | 0 | no | - |
| `real_repos/ripgrep_0_crates_printer_src_standard_rs` | 282409 | **gumtree** | TIMEOUT | 30729.85 | 41577.30 | 240.89 | 0 | 0 | no | - |
| `real_repos/ripgrep_11_crates_core_flags_hiargs_rs` | 124330 | **treediff** | OK | 173.55 | 173.67 | 15.28 | 8 | 1 | no | yes |
| `real_repos/ripgrep_11_crates_core_flags_hiargs_rs` | 124330 | **difftastic** | OK | 1224.18 | 1237.52 | 44.59 | 0 | 0 | no | - |
| `real_repos/ripgrep_11_crates_core_flags_hiargs_rs` | 124330 | **diffmantic** | OK | 441.29 | 451.45 | 38.77 | 0 | 0 | no | - |
| `real_repos/ripgrep_11_crates_core_flags_hiargs_rs` | 124330 | **diffsitter** | OK | 464.76 | 474.92 | 27.72 | 0 | 0 | no | - |
| `real_repos/ripgrep_11_crates_core_flags_hiargs_rs` | 124330 | **gumtree** | OK | 10832.35 | 11795.61 | 239.77 | 20 | 0 | no | - |
| `real_repos/ripgrep_4_crates_core_flags_hiargs_rs` | 131671 | **treediff** | OK | 132.63 | 139.88 | 15.79 | 2 | 0 | no | yes |
| `real_repos/ripgrep_4_crates_core_flags_hiargs_rs` | 131671 | **difftastic** | OK | 1527.64 | 1968.78 | 246.94 | 0 | 0 | no | - |
| `real_repos/ripgrep_4_crates_core_flags_hiargs_rs` | 131671 | **diffmantic** | OK | 388.86 | 395.59 | 39.04 | 0 | 0 | no | - |
| `real_repos/ripgrep_4_crates_core_flags_hiargs_rs` | 131671 | **diffsitter** | OK | 289.01 | 294.94 | 27.88 | 0 | 0 | no | - |
| `real_repos/ripgrep_4_crates_core_flags_hiargs_rs` | 131671 | **gumtree** | OK | 10633.16 | 10853.56 | 239.36 | 54 | 0 | no | - |
| `real_repos/ripgrep_6_crates_printer_src_util_rs` | 46949 | **treediff** | OK | 115.48 | 116.11 | 9.54 | 6 | 0 | no | yes |
| `real_repos/ripgrep_6_crates_printer_src_util_rs` | 46949 | **difftastic** | OK | 610.73 | 645.07 | 23.36 | 0 | 0 | no | - |
| `real_repos/ripgrep_6_crates_printer_src_util_rs` | 46949 | **diffmantic** | OK | 299.89 | 323.39 | 30.51 | 0 | 0 | no | - |
| `real_repos/ripgrep_6_crates_printer_src_util_rs` | 46949 | **diffsitter** | OK | 167.51 | 172.57 | 16.68 | 0 | 0 | no | - |
| `real_repos/ripgrep_6_crates_printer_src_util_rs` | 46949 | **gumtree** | OK | 5580.13 | 5643.12 | 230.91 | 12 | 0 | no | - |
| `scaling/rust_100_fns` | 12349 | **treediff** | OK | 94.80 | 96.53 | 8.19 | 1 | 1 | no | yes |
| `scaling/rust_100_fns` | 12349 | **difftastic** | OK | 463.25 | 466.71 | 11.17 | 0 | 0 | no | - |
| `scaling/rust_100_fns` | 12349 | **diffmantic** | OK | 194.40 | 351.99 | 25.01 | 0 | 0 | no | - |
| `scaling/rust_100_fns` | 12349 | **diffsitter** | OK | 144.34 | 160.59 | 13.65 | 0 | 0 | no | - |
| `scaling/rust_100_fns` | 12349 | **gumtree** | OK | 3411.08 | 3448.84 | 224.69 | 2 | 0 | no | - |
| `scaling/rust_12000_fns` | 1637352 | **treediff** | OK | 1316.29 | 1316.29 | 208.89 | 1 | 1 | no | yes |
| `scaling/rust_12000_fns` | 1637352 | **difftastic** | OK | 7975.15 | 7975.15 | 363.55 | 0 | 0 | no | - |
| `scaling/rust_12000_fns` | 1637352 | **diffmantic** | OK | 258.97 | 258.97 | 33.20 | 0 | 0 | no | - |
| `scaling/rust_12000_fns` | 1637352 | **diffsitter** | OK | 3170.18 | 3170.18 | 333.95 | 0 | 0 | no | - |
| `scaling/rust_12000_fns` | 1637352 | **gumtree** | TIMEOUT | 270567.07 | 270567.07 | 1269.88 | 2 | 0 | no | - |
| `scaling/rust_1500_fns` | 197350 | **treediff** | OK | 222.01 | 238.14 | 32.12 | 1 | 1 | no | yes |
| `scaling/rust_1500_fns` | 197350 | **difftastic** | OK | 1244.10 | 1258.68 | 53.00 | 0 | 0 | no | - |
| `scaling/rust_1500_fns` | 197350 | **diffmantic** | OK | 1055.72 | 1212.88 | 85.53 | 0 | 0 | no | - |
| `scaling/rust_1500_fns` | 197350 | **diffsitter** | OK | 396.50 | 419.05 | 51.24 | 0 | 0 | no | - |
| `scaling/rust_1500_fns` | 197350 | **gumtree** | TIMEOUT | 21356.86 | 22974.17 | 243.05 | 2 | 0 | no | - |
| `scaling/rust_5000_fns` | 673350 | **treediff** | OK | 588.27 | 588.27 | 90.16 | 1 | 1 | no | yes |
| `scaling/rust_5000_fns` | 673350 | **difftastic** | OK | 3238.45 | 3238.45 | 164.41 | 0 | 0 | no | - |
| `scaling/rust_5000_fns` | 673350 | **diffmantic** | OK | 7367.69 | 7367.69 | 364.21 | 0 | 0 | no | - |
| `scaling/rust_5000_fns` | 673350 | **diffsitter** | OK | 1208.59 | 1208.59 | 167.80 | 0 | 0 | no | - |
| `scaling/rust_5000_fns` | 673350 | **gumtree** | TIMEOUT | 71203.64 | 71203.64 | 567.16 | 2 | 0 | no | - |
| `scaling/rust_500_fns` | 64348 | **treediff** | OK | 135.03 | 141.09 | 13.27 | 1 | 1 | no | yes |
| `scaling/rust_500_fns` | 64348 | **difftastic** | OK | 684.37 | 685.14 | 26.36 | 0 | 0 | no | - |
| `scaling/rust_500_fns` | 64348 | **diffmantic** | OK | 387.42 | 397.42 | 42.81 | 0 | 0 | no | - |
| `scaling/rust_500_fns` | 64348 | **diffsitter** | OK | 214.73 | 215.01 | 22.00 | 0 | 0 | no | - |
| `scaling/rust_500_fns` | 64348 | **gumtree** | OK | 7818.35 | 8091.18 | 239.14 | 2 | 0 | no | - |
