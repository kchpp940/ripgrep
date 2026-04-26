//! Performance regression check for ripgrep.
//!
//! # Test Entry
//!
//! File: `tests/perf.rs`
//! Loaded by: `tests/tests.rs` (main test entry)
//!
//! # Run Commands
//!
//! Basic run (debug mode, prints metrics only):
//! ```bash
//! cargo test --test integration perf_smoke -- --ignored --nocapture
//! ```
//!
//! Release mode (meaningful timing):
//! ```bash
//! cargo test --test integration perf_smoke --release -- --ignored --nocapture
//! ```
//!
//! With correctness assertions:
//! ```bash
//! PERF_CHECK=1 cargo test --test integration perf_smoke --release -- --ignored --nocapture
//! ```
//!
//! With regression check (同机多轮中位数相对阈值):
//! ```bash
//! PERF_CHECK_REGRESSION=1 cargo test --test integration perf_smoke --release -- --ignored --nocapture
//! ```
//!
//! # Environment Variables
//!
//! - `PERF_CHECK=1`: Enable correctness assertions
//! - `PERF_CHECK_REGRESSION=1`: Enable same-machine regression check
//! - `PERF_WARMUP=N`: Number of warmup runs (default: 1)
//! - `PERF_RUNS=N`: Number of measurement runs (default: 5)
//! - `PERF_THRESHOLD=0.2`: Regression threshold (default: 0.2 = 20%)
//! - `PERF_BASELINE_MEDIAN=0.005`: Known baseline median (seconds) for regression check
//!
//! # Regression Detection Logic
//!
//! When `PERF_CHECK_REGRESSION=1`:
//! 1. Run N warmup + M measurement iterations
//! 2. Calculate median of `elapsed_total_secs` from M measurements
//! 3. Compare to `PERF_BASELINE_MEDIAN` (user-provided baseline)
//! 4. If median > baseline * (1 + threshold), fail
//!
//! This is ONLY valid when baseline was established on the SAME machine.

use std::env;
use std::time::{Duration, Instant};

use serde_derive::Deserialize;
use serde_json as json;

use crate::util::Dir;

// ============================================================================
// CORE CODE FRAGMENT 1: 构造固定语料
// ============================================================================

/// 9 个 .rs 文件 + 1 个 .txt 文件（作为过滤控制）
/// 每个文件包含已知数量的 TODO/FIXME
const CORPUS: &[(&str, &str)] = &[
    (
        "src/f1.rs",
        "// TODO: a\n// FIXME: b\n// TODO: c\n",  // TODO:2, FIXME:1 = 3
    ),
    (
        "src/f2.rs",
        "// FIXME: d\n// TODO: e\n// TODO: f\n",  // TODO:2, FIXME:1 = 3
    ),
    (
        "src/f3.rs",
        "// TODO: g\n",  // TODO:1 = 1
    ),
    (
        ".hidden/mod.rs",
        "// TODO: h\n// FIXME: i\n",  // 隐藏目录, TODO:1, FIXME:1 = 2
    ),
    (
        "tests/t1.rs",
        "// TODO: j\n// FIXME: k\n// TODO: l\n// FIXME: m\n",  // TODO:2, FIXME:2 = 4
    ),
    (
        "benches/b1.rs",
        "// TODO: n\n// FIXME: o\n",  // TODO:1, FIXME:1 = 2
    ),
    (
        "examples/ex1.rs",
        "// TODO: p\n",  // TODO:1 = 1
    ),
    (
        "src/old.rs",
        "// FIXME: q\n// FIXME: r\n// TODO: s\n",  // TODO:1, FIXME:2 = 3
    ),
    (
        "src/async/f.rs",
        "// TODO: t\n// FIXME: u\n// TODO: v\n",  // TODO:2, FIXME:1 = 3
    ),
    (
        "not_rust.txt",
        "TODO: this is .txt, should be filtered by -g '*.rs'\n",  // 过滤掉
    ),
];

/// 预期正确性值（手动统计 CORPUS 得出）
const EXPECTED: Expected = Expected {
    files_searched: 9,     // 9 个 .rs 文件
    files_with_match: 9,   // 全部有匹配
    total_matches: 22,     // 3+3+1+2+4+2+1+3+3 = 22
};

struct Expected {
    files_searched: u64,
    files_with_match: u64,
    total_matches: u64,
}

/// 在测试目录中构造语料
fn build_corpus(dir: &Dir) {
    for (path, content) in CORPUS {
        dir.create(path, content);
    }
}

// ============================================================================
// CORE CODE FRAGMENT 2: 解析 JSON Summary
// ============================================================================

/// 仅解析我们需要的 JSON 字段
#[derive(Debug, Deserialize)]
#[serde(tag = "type", content = "data")]
enum Msg {
    Summary(Summary),
    #[serde(other)]
    Other,
}

#[derive(Debug, Deserialize)]
struct Summary {
    elapsed_total: DurationField,
    stats: Stats,
}

#[derive(Debug, Deserialize)]
struct Stats {
    #[serde(rename = "elapsed")]
    search_time: DurationField,  // 聚合的搜索时间
    searches: u64,               // 文件遍历数
    searches_with_match: u64,    // 有匹配的文件数
    bytes_searched: u64,         // 匹配阶段处理字节数
    bytes_printed: u64,          // 输出阶段字节数
    matches: u64,                // 总匹配数
}

#[derive(Debug, Deserialize)]
struct DurationField {
    #[serde(flatten)]
    inner: Duration,
}

/// 一次运行的指标
#[derive(Debug, Clone)]
struct Metrics {
    wall_secs: f64,              // 测试框架测量的时间
    elapsed_total_secs: f64,     // JSON 中的总时间
    search_secs: f64,            // JSON 中的搜索时间
    files_searched: u64,         // 遍历指标
    files_with_match: u64,
    bytes_searched: u64,         // 匹配指标
    bytes_printed: u64,          // 输出指标
    total_matches: u64,
}

/// 从 JSON 输出解析指标
fn parse_json_output(json_str: &str, wall_time: Duration) -> Metrics {
    let messages: Vec<Msg> = json::Deserializer::from_str(json_str)
        .into_iter()
        .collect::<Result<_, _>>()
        .expect("JSON parse failed");

    for msg in messages {
        if let Msg::Summary(s) = msg {
            return Metrics {
                wall_secs: wall_time.as_secs_f64(),
                elapsed_total_secs: s.elapsed_total.inner.as_secs_f64(),
                search_secs: s.search_time.inner.as_secs_f64(),
                files_searched: s.stats.searches,
                files_with_match: s.stats.searches_with_match,
                bytes_searched: s.stats.bytes_searched,
                bytes_printed: s.stats.bytes_printed,
                total_matches: s.stats.matches,
            };
        }
    }
    panic!("No summary message found");
}

// ============================================================================
// CORE CODE FRAGMENT 3: 执行命令
// ============================================================================

/// 目标命令: rg -n --json --hidden -g '*.rs' 'TODO|FIXME' .
fn run_once(dir: &Dir) -> Metrics {
    let mut cmd = dir.command();
    cmd.arg("-n")
        .arg("--json")
        .arg("--hidden")
        .arg("-g")
        .arg("*.rs")
        .arg("TODO|FIXME")
        .arg(".");

    let start = Instant::now();
    let output = cmd.output();
    let wall_time = start.elapsed();

    let stdout = String::from_utf8_lossy(&output.stdout);
    parse_json_output(&stdout, wall_time)
}

// ============================================================================
// 统计工具
// ============================================================================

fn median(values: &[f64]) -> f64 {
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = sorted.len();
    if n % 2 == 0 {
        (sorted[n / 2 - 1] + sorted[n / 2]) / 2.0
    } else {
        sorted[n / 2]
    }
}

// ============================================================================
// 配置（从环境变量读取）
// ============================================================================

struct Config {
    check: bool,                    // PERF_CHECK=1: 启用正确性断言
    check_regression: bool,         // PERF_CHECK_REGRESSION=1: 启用回归检查
    warmup: usize,                  // PERF_WARMUP
    runs: usize,                    // PERF_RUNS
    threshold: f64,                 // PERF_THRESHOLD (0.2 = 20%)
    baseline_median: Option<f64>,  // PERF_BASELINE_MEDIAN (已知基线，秒)
}

impl Config {
    fn from_env() -> Self {
        Config {
            check: env::var("PERF_CHECK").is_ok(),
            check_regression: env::var("PERF_CHECK_REGRESSION").is_ok(),
            warmup: env::var("PERF_WARMUP")
                .map(|s| s.parse().unwrap_or(1))
                .unwrap_or(1),
            runs: env::var("PERF_RUNS")
                .map(|s| s.parse().unwrap_or(5))
                .unwrap_or(5),
            threshold: env::var("PERF_THRESHOLD")
                .map(|s| s.parse().unwrap_or(0.2))
                .unwrap_or(0.2),
            baseline_median: env::var("PERF_BASELINE_MEDIAN")
                .ok()
                .and_then(|s| s.parse().ok()),
        }
    }
}

// ============================================================================
// 主测试
// ============================================================================

/// 性能烟雾测试
///
/// 默认行为（无环境变量）：
///   - 仅运行 + 打印指标
///   - 不做任何断言
///   - 普通 CI 不会失败
///
/// PERF_CHECK=1：
///   - 增加正确性断言（files_searched, files_with_match, total_matches）
///
/// PERF_CHECK_REGRESSION=1：
///   - 需要同时设置 PERF_BASELINE_MEDIAN=<基线秒数>
///   - 同机多轮中位数相对阈值检查
///   - 如果当前中位数 > 基线 * (1 + threshold)，失败
#[test]
#[ignore]
fn perf_smoke() {
    let config = Config::from_env();
    let (dir, _) = crate::util::setup("perf_smoke");

    // ===== 步骤 1: 构造语料 =====
    build_corpus(&dir);

    // ===== 打印配置 =====
    println!("\n========================================");
    println!("  RIPGREP PERFORMANCE SMOKE TEST");
    println!("========================================");
    println!();
    println!("Command: rg -n --json --hidden -g '*.rs' 'TODO|FIXME' .");
    println!();
    println!("Environment:");
    println!("  PERF_CHECK={}", if config.check { "1" } else { "0" });
    println!("  PERF_CHECK_REGRESSION={}", if config.check_regression { "1" } else { "0" });
    println!("  PERF_WARMUP={}", config.warmup);
    println!("  PERF_RUNS={}", config.runs);
    println!("  PERF_THRESHOLD={}", config.threshold);
    println!("  PERF_BASELINE_MEDIAN={:?}", config.baseline_median);
    println!();

    // ===== 步骤 2: Warmup =====
    if config.warmup > 0 {
        println!("Warmup ({} runs)...", config.warmup);
        for i in 0..config.warmup {
            let m = run_once(&dir);
            println!("  Warmup {}: {:.3}s, {} matches", i + 1, m.wall_secs, m.total_matches);
        }
        println!();
    }

    // ===== 步骤 3: 测量运行 =====
    println!("Measurement ({} runs)...", config.runs);
    let mut all_metrics: Vec<Metrics> = Vec::new();

    for i in 0..config.runs {
        let m = run_once(&dir);

        // PERF_CHECK=1 时做正确性断言
        if config.check {
            assert_eq!(m.files_searched, EXPECTED.files_searched,
                "files_searched mismatch: expected {}, got {}",
                EXPECTED.files_searched, m.files_searched);
            assert_eq!(m.files_with_match, EXPECTED.files_with_match,
                "files_with_match mismatch");
            assert_eq!(m.total_matches, EXPECTED.total_matches,
                "total_matches mismatch");
        }

        all_metrics.push(m.clone());

        // 打印本次指标
        println!("\n--- Run {} ---", i + 1);
        println!("  Wall time:       {:.3}s", m.wall_secs);
        println!("  Elapsed total:   {:.3}s (from JSON)", m.elapsed_total_secs);
        println!("  Search time:     {:.3}s (from JSON)", m.search_secs);
        println!();
        println!("  Traversal:       files_searched={}", m.files_searched);
        println!("  Matching:        bytes_searched={}, matches={}",
            m.bytes_searched, m.total_matches);
        println!("  Output:          bytes_printed={}", m.bytes_printed);
    }

    // ===== 步骤 4: 汇总统计 =====
    let elapsed_values: Vec<f64> = all_metrics.iter().map(|m| m.elapsed_total_secs).collect();
    let wall_values: Vec<f64> = all_metrics.iter().map(|m| m.wall_secs).collect();

    let elapsed_median = median(&elapsed_values);
    let wall_median = median(&wall_values);

    println!("\n========================================");
    println!("  SUMMARY");
    println!("========================================");
    println!();
    println!("  Elapsed total (from JSON):");
    println!("    Median: {:.3}s", elapsed_median);
    println!();
    println!("  Wall time (test measured):");
    println!("    Median: {:.3}s", wall_median);
    println!();

    // 打印 JSON 格式（用于保存基线）
    println!("--- JSON Output (for baseline) ---");
    let json_out = json::json!({
        "runs": config.runs,
        "elapsed_total_median": elapsed_median,
        "wall_time_median": wall_median,
        "measurements": all_metrics.iter().map(|m| {
            json::json!({
                "elapsed_total_secs": m.elapsed_total_secs,
                "wall_secs": m.wall_secs,
                "files_searched": m.files_searched,
                "bytes_searched": m.bytes_searched,
                "bytes_printed": m.bytes_printed,
                "total_matches": m.total_matches,
            })
        }).collect::<Vec<_>>(),
    });
    println!("{}", json::to_string_pretty(&json_out).unwrap());

    // ===== 步骤 5: 可选的回归检查 =====
    if config.check_regression {
        println!("\n========================================");
        println!("  REGRESSION CHECK");
        println!("========================================");

        // 必须提供基线
        let baseline = match config.baseline_median {
            Some(b) => b,
            None => {
                println!();
                println!("WARNING: PERF_CHECK_REGRESSION=1 but no PERF_BASELINE_MEDIAN set.");
                println!("         Skipping regression check.");
                println!();
                println!("To establish a baseline on THIS machine:");
                println!("  1. Run: cargo test --test integration perf_smoke --release -- --ignored --nocapture");
                println!("  2. Note the 'elapsed_total_median' value");
                println!("  3. Future runs: PERF_CHECK_REGRESSION=1 PERF_BASELINE_MEDIAN=0.005 cargo test ...");
                println!();
                return;
            }
        };

        // 计算阈值
        let limit = baseline * (1.0 + config.threshold);

        println!();
        println!("  Baseline median: {:.3}s", baseline);
        println!("  Current median:  {:.3}s", elapsed_median);
        println!("  Threshold:       {:.3}s ({}% slower)",
            limit, config.threshold * 100.0);
        println!();

        if elapsed_median > limit {
            let pct = (elapsed_median - baseline) / baseline * 100.0;
            println!("  REGRESSION DETECTED: {:.1}% slower than baseline", pct);
            println!();
            panic!("Performance regression: median {:.3}s > threshold {:.3}s",
                elapsed_median, limit);
        }

        println!("  OK: current median within threshold");
        println!();
    }

    // ===== 默认：仅打印，不失败 =====
    if !config.check && !config.check_regression {
        println!();
        println!("========================================");
        println!("  DONE (metrics printed, no assertions)");
        println!("========================================");
        println!();
        println!("To enable correctness checks: PERF_CHECK=1");
        println!("To enable regression checks:  PERF_CHECK_REGRESSION=1 PERF_BASELINE_MEDIAN=<seconds>");
        println!();
    }
}
