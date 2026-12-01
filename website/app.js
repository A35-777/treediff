const DEMOS = [
  {
    id: "move",
    label: "Move & Reorder (Rust)",
    left: `pub fn parse_header(buf: &[u8]) -> Option<u32> {\n    if buf.len() < 4 { return None; }\n    Some(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))\n}\n\npub fn checksum(data: &[u8]) -> u32 {\n    data.iter().fold(0u32, |a, &b| a.wrapping_add(b as u32))\n}`,
    right: `pub fn checksum(data: &[u8]) -> u32 {\n    data.iter().fold(0u32, |a, &b| a.wrapping_add(b as u32))\n}\n\npub fn parse_header(buf: &[u8]) -> Option<u32> {\n    if buf.len() < 4 { return None; }\n    Some(u32::from_le_bytes([buf[0], buf[1], buf[2], buf[3]]))\n}`,
    output: `=== left.rs -> right.rs (rust) ===\nStructural Intelligence:\n  [MOVE] function_item \`parse_header\`: L1-4 -> L5-8 (conf 1.00)\n[strategy=merkle-hybrid | moves=1 | renames=0 | verified=true]`,
    badges: [
      { cls: "move", text: "MOVE: parse_header (L1-4 -> L5-8)" },
      { cls: "verified", text: "reconstruction_verified: true" }
    ]
  },
  {
    id: "rename",
    label: "Symbol Rename (Python)",
    left: `def compute_discount(cart_items, promo_rate):\n    subtotal = 0.0\n    for item in cart_items:\n        subtotal += item.price * item.qty\n    return subtotal * (1.0 - promo_rate)`,
    right: `def calculate_rebate(order_lines, coupon_ratio):\n    gross_amount = 0.0\n    for line in order_lines:\n        gross_amount += line.price * line.qty\n    return gross_amount * (1.0 - coupon_ratio)`,
    output: `=== left.py -> right.py (python) ===\nStructural Intelligence:\n  [RENAME] \`subtotal\` -> \`gross_amount\` (3 occurrences, conf 0.90)\n  [RENAME] \`promo_rate\` -> \`coupon_ratio\` (2 occurrences, conf 0.85)\n  [UPDATE] identifier L1: \`compute_discount\` -> \`calculate_rebate\`\n[strategy=merkle-hybrid | alpha_hash matched | verified=true]`,
    badges: [
      { cls: "rename", text: "alpha_hash structural match" },
      { cls: "rename", text: "RENAME: subtotal -> gross_amount (3x)" },
      { cls: "verified", text: "reconstruction_verified: true" }
    ]
  },
  {
    id: "error",
    label: "Malformed Recovery (Rust)",
    left: `fn intact_one(x: i32) -> i32 { x * 3 + 1 }\nfn broken_mid(a: i32, {\n    let v = a + ??? ;\n}`,
    right: `fn intact_one(x: i32) -> i32 { x * 3 + 2 }\nfn broken_mid(a: i32, {\n    let v = a + ??? ;\n}`,
    output: `=== left.rs -> right.rs (rust) ===\n  [UPDATE] integer_literal L1: \`1\` -> \`2\`\n[left_parse_errors=1 | right_parse_errors=1 | used_fallback_parser=false | verified=true]`,
    badges: [
      { cls: "rename", text: "Partial AST + ERROR recovery" },
      { cls: "verified", text: "Zero line-diff fallback" }
    ]
  },
  {
    id: "cross",
    label: "Cross-File Move (Repo)",
    left: `// math.rs\npub fn helper_calc(a: i32, b: i32) -> i32 {\n    let s = a + b;\n    s * 2\n}`,
    right: `// utils.rs\npub fn helper_calc_v2(x: i32, y: i32) -> i32 {\n    let sum = x + y;\n    sum * 2\n}`,
    output: `Treediff Repository Summary: left -> right (2/2 files changed)\nCross-File Structural Moves (1):\n  [CROSS-MOVE] function_item \`helper_calc\` -> renamed \`helper_calc_v2\` : math.rs:L1-4 -> utils.rs:L3-6 (conf 0.90)`,
    badges: [
      { cls: "move", text: "CROSS-MOVE: math.rs -> utils.rs" },
      { cls: "rename", text: "Renamed: helper_calc -> helper_calc_v2" }
    ]
  }
];

function initExplorer() {
  const tabs = document.getElementById("demo-tabs");
  const left = document.getElementById("demo-left");
  const right = document.getElementById("demo-right");
  const out = document.getElementById("demo-output");
  const badges = document.getElementById("demo-badges");

  function select(idx) {
    const d = DEMOS[idx];
    [...tabs.children].forEach((b, i) => b.classList.toggle("active", i === idx));
    left.textContent = d.left;
    right.textContent = d.right;
    out.textContent = d.output;
    badges.innerHTML = d.badges.map(b => `<span class="pill ${b.cls}">${b.text}</span>`).join("");
  }

  DEMOS.forEach((d, idx) => {
    const btn = document.createElement("button");
    btn.className = "tab-btn";
    btn.textContent = d.label;
    btn.onclick = () => select(idx);
    tabs.appendChild(btn);
  });
  select(0);
}

async function initBenchmarks() {
  const meta = document.getElementById("bench-meta");
  const tbody = document.getElementById("bench-tbody");
  try {
    const resp = await fetch("data/benchmarks.json");
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = await resp.json();
    meta.textContent = `Measured on ${data.environment.os} (${data.environment.processor}) · Captured ${data.timestamp}`;

    const maxMsByPair = {};
    for (const r of data.records) {
      maxMsByPair[r.pair] = Math.max(maxMsByPair[r.pair] || 1, r.p50_ms);
    }

    tbody.innerHTML = data.records.map(r => {
      const status = r.ok ? "OK" : (r.timed_out ? "TIMEOUT" : `ERR(${r.rc})`);
      const pct = Math.max(4, Math.round((r.p50_ms / maxMsByPair[r.pair]) * 100));
      const barCls = r.tool === "treediff" ? "bar treediff" : "bar";
      return `<tr>
        <td><code>${r.pair}</code></td>
        <td class="num">${r.bytes.toLocaleString()} B</td>
        <td><strong>${r.tool}</strong></td>
        <td>${status}</td>
        <td class="num">
          <div class="bar-wrap" style="justify-content:flex-end;">
            <span>${r.p50_ms.toFixed(1)}</span>
            <div class="${barCls}" style="width:${pct}px; max-width:90px;"></div>
          </div>
        </td>
        <td class="num">${r.peak_mb.toFixed(1)}</td>
        <td class="num">${r.moves_detected}</td>
        <td class="num">${r.renames_detected}</td>
        <td>${r.fallback ? "yes" : "no"}</td>
      </tr>`;
    }).join("");
  } catch (err) {
    meta.textContent = "Run `python benches/runner.py && python benches/generate_report.py` and serve website/ over HTTP to view live benchmark data.";
  }
}

initExplorer();
initBenchmarks();
