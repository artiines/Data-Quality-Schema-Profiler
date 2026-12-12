use profiler_core::profile_auto;
use std::env;
use std::fs;
use std::process;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() < 2 {
        eprintln!("Usage: profiler-cli <path-to-csv-or-json> [--json]");
        process::exit(1);
    }

    let path = &args[1];
    let json_mode = args.iter().any(|a| a == "--json");

    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("Failed to read '{path}': {e}");
            process::exit(1);
        }
    };

    let profile = match profile_auto(&content, Some(path)) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("Profiling error: {e}");
            process::exit(1);
        }
    };

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&profile).unwrap());
        return;
    }

    println!("=== Data Quality Report ({}) ===", profile.format.to_uppercase());
    println!(
        "Score: {}/100 | Shape: {} rows x {} cols | Completeness: {}% | Duplicates: {} | Time: {:.2} ms",
        profile.quality_score,
        profile.row_count,
        profile.column_count,
        profile.overall_completeness_pct,
        profile.duplicate_rows,
        profile.elapsed_ms
    );

    if !profile.warnings.is_empty() {
        println!("\nWarnings:");
        for w in &profile.warnings {
            println!("  - [{}] {}", w.severity.to_uppercase(), w.message);
        }
    }

    println!("\nColumns:");
    for col in &profile.columns {
        println!(
            "  * {:<18} {:<8} nulls: {:>3} ({:>5.1}%)  unique: {:>4}  mismatches: {}  outliers: {}",
            col.name,
            format!("{:?}", col.inferred_type),
            col.null_count,
            col.null_pct,
            col.unique_count,
            col.type_mismatch_count,
            col.outlier_count
        );
    }
}
