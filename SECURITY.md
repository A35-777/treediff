# Security Policy

## Threat Model
Treediff treats all analyzed source files, directory trees, and Git repositories as **untrusted input**:
- Analyzed source code is **never** executed, compiled, or evaluated.
- Tree traversal uses iterative stacks with bounded depth (`ParseConfig::max_depth`, default `1024`) to prevent stack overflow on deeply nested inputs.
- Input sizes are bounded (`ParseConfig::max_bytes`, default `16 MiB`) and parser timeouts are configurable (`ParseConfig::timeout_micros`).
- Directory walking does not follow symlinks (`follow_links(false)`).
- Binary files (NUL byte detection) are skipped safely.

## Reporting a Vulnerability
Please open a GitHub Security Advisory or email the maintainers with reproduction details and minimal test inputs rather than disclosing unpatched parser/memory issues publicly.
