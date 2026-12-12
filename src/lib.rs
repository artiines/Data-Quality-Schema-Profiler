use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum InferredType {
    Integer,
    Float,
    Boolean,
    Date,
    String,
    Empty,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValueCount {
    pub value: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnProfile {
    pub name: String,
    pub inferred_type: InferredType,
    pub non_null_count: usize,
    pub null_count: usize,
    pub null_pct: f64,
    pub unique_count: usize,
    pub cardinality_pct: f64,
    pub type_mismatch_count: usize,
    pub min: Option<f64>,
    pub median: Option<f64>,
    pub max: Option<f64>,
    pub mean: Option<f64>,
    pub std_dev: Option<f64>,
    pub outlier_count: usize,
    pub semantic_hint: Option<String>,
    pub top_values: Vec<ValueCount>,
    pub sample_values: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QualityWarning {
    pub severity: String, // "high" | "medium" | "low"
    pub column: Option<String>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatasetProfile {
    pub format: String,
    pub row_count: usize,
    pub column_count: usize,
    pub duplicate_rows: usize,
    pub overall_completeness_pct: f64,
    pub quality_score: u8,
    pub elapsed_ms: f64,
    pub columns: Vec<ColumnProfile>,
    pub warnings: Vec<QualityWarning>,
    pub recommendations: Vec<String>,
}

fn is_null_like(raw: &str) -> bool {
    let t = raw.trim();
    t.is_empty()
        || t.eq_ignore_ascii_case("null")
        || t.eq_ignore_ascii_case("na")
        || t.eq_ignore_ascii_case("n/a")
        || t.eq_ignore_ascii_case("nan")
        || t.eq_ignore_ascii_case("none")
}

fn is_bool_like(s: &str) -> bool {
    matches!(
        s.to_ascii_lowercase().as_str(),
        "true" | "false" | "yes" | "no"
    )
}

fn is_date_like(s: &str) -> bool {
    // Matches common ISO-like dates: YYYY-MM-DD or YYYY/MM/DD (with optional time suffix)
    let bytes = s.as_bytes();
    if bytes.len() < 10 {
        return false;
    }
    let sep1 = bytes[4];
    let sep2 = bytes[7];
    (sep1 == b'-' || sep1 == b'/')
        && sep2 == sep1
        && bytes[0..4].iter().all(|b| b.is_ascii_digit())
        && bytes[5..7].iter().all(|b| b.is_ascii_digit())
        && bytes[8..10].iter().all(|b| b.is_ascii_digit())
}

fn is_email_like(s: &str) -> bool {
    if let Some((local, domain)) = s.split_once('@') {
        !local.is_empty()
            && !local.contains(' ')
            && domain.contains('.')
            && !domain.starts_with('.')
            && !domain.ends_with('.')
            && !domain.contains(' ')
    } else {
        false
    }
}

fn is_url_like(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    (lower.starts_with("http://") || lower.starts_with("https://")) && s.len() > 10 && !s.contains(' ')
}

fn is_uuid_like(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 36
        && b[8] == b'-'
        && b[13] == b'-'
        && b[18] == b'-'
        && b[23] == b'-'
        && b.iter().enumerate().all(|(i, c)| matches!(i, 8 | 13 | 18 | 23) || c.is_ascii_hexdigit())
}

fn detect_semantic_hint(values: &[String]) -> Option<String> {
    if values.is_empty() {
        return None;
    }
    let sample = &values[..values.len().min(200)];
    let n = sample.len();
    let threshold = (n as f64 * 0.70).ceil() as usize;

    if sample.iter().filter(|v| is_email_like(v)).count() >= threshold {
        return Some("Email".to_string());
    }
    if sample.iter().filter(|v| is_url_like(v)).count() >= threshold {
        return Some("URL".to_string());
    }
    if sample.iter().filter(|v| is_uuid_like(v)).count() >= threshold {
        return Some("UUID".to_string());
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CellKind {
    Integer,
    Float,
    Boolean,
    Date,
    String,
}

fn classify_cell(s: &str) -> CellKind {
    if s.parse::<i64>().is_ok() {
        CellKind::Integer
    } else if s.parse::<f64>().is_ok() && s.parse::<f64>().map(|v| v.is_finite()).unwrap_or(false) {
        CellKind::Float
    } else if is_bool_like(s) {
        CellKind::Boolean
    } else if is_date_like(s) {
        CellKind::Date
    } else {
        CellKind::String
    }
}

fn infer_column_type(kinds: &[CellKind]) -> (InferredType, usize) {
    if kinds.is_empty() {
        return (InferredType::Empty, 0);
    }

    let mut int_c = 0usize;
    let mut float_c = 0usize;
    let mut bool_c = 0usize;
    let mut date_c = 0usize;
    let mut str_c = 0usize;

    for &k in kinds {
        match k {
            CellKind::Integer => int_c += 1,
            CellKind::Float => float_c += 1,
            CellKind::Boolean => bool_c += 1,
            CellKind::Date => date_c += 1,
            CellKind::String => str_c += 1,
        }
    }

    let total = kinds.len();
    let numeric_c = int_c + float_c;

    // Dominant type if >= 60% of non-null cells match
    let threshold = (total as f64 * 0.60).ceil() as usize;
    if int_c >= threshold {
        return (InferredType::Integer, total - int_c);
    }
    if numeric_c >= threshold {
        return (InferredType::Float, total - numeric_c);
    }
    if bool_c >= threshold {
        return (InferredType::Boolean, total - bool_c);
    }
    if date_c >= threshold {
        return (InferredType::Date, total - date_c);
    }
    if str_c == total {
        return (InferredType::String, 0);
    }

    (InferredType::String, 0)
}

fn profile_table(format: &str, headers: Vec<String>, rows: Vec<Vec<String>>) -> Result<DatasetProfile, String> {
    let start = Instant::now();
    if headers.is_empty() {
        return Err("Dataset has no columns.".to_string());
    }

    let row_count = rows.len();
    let col_count = headers.len();

    // Count duplicate rows
    let mut seen_rows: HashSet<Vec<String>> = HashSet::with_capacity(row_count);
    let mut duplicate_rows = 0usize;
    for r in &rows {
        if !seen_rows.insert(r.clone()) {
            duplicate_rows += 1;
        }
    }

    let mut total_cells = row_count * col_count;
    let mut total_non_null = 0usize;
    let mut columns = Vec::with_capacity(col_count);
    let mut warnings = Vec::new();

    if duplicate_rows > 0 {
        let dup_pct = (duplicate_rows as f64 / row_count.max(1) as f64) * 100.0;
        warnings.push(QualityWarning {
            severity: if dup_pct > 5.0 { "high" } else { "medium" }.to_string(),
            column: None,
            message: format!("Found {duplicate_rows} duplicate rows ({dup_pct:.1}% of dataset)."),
        });
    }

    for (col_idx, col_name) in headers.iter().enumerate() {
        let mut null_count = 0usize;
        let mut non_null_values: Vec<String> = Vec::new();
        let mut kinds: Vec<CellKind> = Vec::new();
        let mut freq: HashMap<String, usize> = HashMap::new();

        for r in &rows {
            let cell = r.get(col_idx).map(|s| s.trim()).unwrap_or("");
            if is_null_like(cell) {
                null_count += 1;
            } else {
                let owned = cell.to_string();
                kinds.push(classify_cell(&owned));
                *freq.entry(owned.clone()).or_insert(0) += 1;
                non_null_values.push(owned);
            }
        }

        let non_null_count = non_null_values.len();
        total_non_null += non_null_count;

        let null_pct = if row_count > 0 {
            (null_count as f64 / row_count as f64) * 100.0
        } else {
            0.0
        };

        let unique_count = freq.len();
        let cardinality_pct = if non_null_count > 0 {
            (unique_count as f64 / non_null_count as f64) * 100.0
        } else {
            0.0
        };

        let (inferred_type, type_mismatch_count) = infer_column_type(&kinds);
        let semantic_hint = if inferred_type == InferredType::String {
            detect_semantic_hint(&non_null_values)
        } else {
            None
        };

        // Numeric stats + IQR outlier detection
        let mut min_v: Option<f64> = None;
        let mut median_v: Option<f64> = None;
        let mut max_v: Option<f64> = None;
        let mut mean_v: Option<f64> = None;
        let mut std_v: Option<f64> = None;
        let mut outlier_count = 0usize;

        if matches!(inferred_type, InferredType::Integer | InferredType::Float) {
            let mut nums: Vec<f64> = non_null_values
                .iter()
                .filter_map(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .collect();

            if !nums.is_empty() {
                nums.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let n = nums.len() as f64;
                let sum: f64 = nums.iter().sum();
                let mean = sum / n;
                let var = nums.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / n;
                let std = var.sqrt();

                min_v = Some(nums[0]);
                let mid = nums.len() / 2;
                let med = if nums.len() % 2 == 0 {
                    (nums[mid - 1] + nums[mid]) / 2.0
                } else {
                    nums[mid]
                };
                median_v = Some((med * 1000.0).round() / 1000.0);
                max_v = Some(nums[nums.len() - 1]);
                mean_v = Some((mean * 1000.0).round() / 1000.0);
                std_v = Some((std * 1000.0).round() / 1000.0);

                if nums.len() >= 4 {
                    let q1_pos = 0.25 * (nums.len() - 1) as f64;
                    let q3_pos = 0.75 * (nums.len() - 1) as f64;
                    let interp = |pos: f64| -> f64 {
                        let lo = pos.floor() as usize;
                        let hi = pos.ceil() as usize;
                        let frac = pos - (lo as f64);
                        nums[lo] + frac * (nums[hi] - nums[lo])
                    };
                    let q1 = interp(q1_pos);
                    let q3 = interp(q3_pos);
                    let iqr = q3 - q1;
                    if iqr > 0.0 {
                        let low = q1 - 1.5 * iqr;
                        let high = q3 + 1.5 * iqr;
                        outlier_count = nums.iter().filter(|&&x| x < low || x > high).count();
                    } else if std > 0.0 {
                        outlier_count = nums
                            .iter()
                            .filter(|&&x| (x - mean).abs() > 2.0 * std)
                            .count();
                    }
                }
            }
        }

        // Top 5 values
        let mut freq_vec: Vec<ValueCount> = freq
            .into_iter()
            .map(|(value, count)| ValueCount { value, count })
            .collect();
        freq_vec.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.value.cmp(&b.value)));
        freq_vec.truncate(5);

        // Up to 3 distinct sample values
        let mut sample_seen = HashSet::new();
        let mut sample_values = Vec::new();
        for v in &non_null_values {
            if sample_seen.insert(v.clone()) {
                sample_values.push(v.clone());
                if sample_values.len() == 3 {
                    break;
                }
            }
        }

        // Column-level warnings
        if null_pct >= 20.0 {
            warnings.push(QualityWarning {
                severity: if null_pct >= 50.0 { "high" } else { "medium" }.to_string(),
                column: Some(col_name.clone()),
                message: format!("'{col_name}' is missing {null_pct:.1}% of values ({null_count} nulls)."),
            });
        }
        if type_mismatch_count > 0 {
            warnings.push(QualityWarning {
                severity: "high".to_string(),
                column: Some(col_name.clone()),
                message: format!(
                    "'{col_name}' inferred as {:?} but has {type_mismatch_count} mismatched value(s).",
                    inferred_type
                ),
            });
        }
        if outlier_count > 0 {
            warnings.push(QualityWarning {
                severity: "low".to_string(),
                column: Some(col_name.clone()),
                message: format!("'{col_name}' has {outlier_count} IQR numeric outlier(s)."),
            });
        }
        if non_null_count > 1 && unique_count == 1 {
            warnings.push(QualityWarning {
                severity: "low".to_string(),
                column: Some(col_name.clone()),
                message: format!("'{col_name}' is constant (only 1 unique value)."),
            });
        }

        columns.push(ColumnProfile {
            name: col_name.clone(),
            inferred_type,
            non_null_count,
            null_count,
            null_pct: (null_pct * 10.0).round() / 10.0,
            unique_count,
            cardinality_pct: (cardinality_pct * 10.0).round() / 10.0,
            type_mismatch_count,
            min: min_v,
            median: median_v,
            max: max_v,
            mean: mean_v,
            std_dev: std_v,
            outlier_count,
            semantic_hint,
            top_values: freq_vec,
            sample_values,
        });
    }

    if total_cells == 0 {
        total_cells = 1;
    }
    let completeness = (total_non_null as f64 / total_cells as f64) * 100.0;

    // Quality score (0..100): penalize missingness, duplicates, and type mismatches
    let total_mismatches: usize = columns.iter().map(|c| c.type_mismatch_count).sum();
    let mismatch_penalty = (total_mismatches as f64 / total_cells as f64) * 100.0 * 1.5;
    let dup_penalty = if row_count > 0 {
        (duplicate_rows as f64 / row_count as f64) * 30.0
    } else {
        0.0
    };
    let raw_score = (completeness - mismatch_penalty - dup_penalty).clamp(0.0, 100.0);

    let elapsed_ms = start.elapsed().as_secs_f64() * 1000.0;

    let mut recommendations = Vec::new();
    if duplicate_rows > 0 {
        recommendations.push(format!(
            "Deduplicate {duplicate_rows} identical row(s) before loading into downstream analytics."
        ));
    }
    for col in &columns {
        if col.type_mismatch_count > 0 {
            recommendations.push(format!(
                "Coerce '{}' to {:?} and map {} invalid token(s) to NULL.",
                col.name, col.inferred_type, col.type_mismatch_count
            ));
        }
        if col.null_pct >= 20.0 {
            recommendations.push(format!(
                "Impute or filter '{}' ({:.1}% missing values).",
                col.name, col.null_pct
            ));
        }
        if col.outlier_count > 0 {
            recommendations.push(format!(
                "Review {} extreme outlier(s) in '{}' (consider winsorizing or log-scaling).",
                col.outlier_count, col.name
            ));
        }
    }

    Ok(DatasetProfile {
        format: format.to_string(),
        row_count,
        column_count: col_count,
        duplicate_rows,
        overall_completeness_pct: (completeness * 10.0).round() / 10.0,
        quality_score: raw_score.round() as u8,
        elapsed_ms: (elapsed_ms * 100.0).round() / 100.0,
        columns,
        warnings,
        recommendations,
    })
}

/// Profile raw CSV text.
pub fn profile_csv(input: &str) -> Result<DatasetProfile, String> {
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .from_reader(input.as_bytes());

    let headers: Vec<String> = reader
        .headers()
        .map_err(|e| format!("Invalid CSV header: {e}"))?
        .iter()
        .map(|h| h.trim().to_string())
        .collect();

    let mut rows = Vec::new();
    for result in reader.records() {
        let record = result.map_err(|e| format!("CSV parse error: {e}"))?;
        let row: Vec<String> = (0..headers.len())
            .map(|i| record.get(i).unwrap_or("").to_string())
            .collect();
        rows.push(row);
    }

    profile_table("csv", headers, rows)
}

/// Profile a JSON array of objects (`[{"col": val}, ...]`).
pub fn profile_json(input: &str) -> Result<DatasetProfile, String> {
    let value: serde_json::Value =
        serde_json::from_str(input).map_err(|e| format!("Invalid JSON: {e}"))?;

    let arr = value
        .as_array()
        .ok_or_else(|| "JSON root must be an array of objects.".to_string())?;

    if arr.is_empty() {
        return Err("JSON array is empty.".to_string());
    }

    let mut header_set = BTreeSet::new();
    for item in arr {
        let obj = item
            .as_object()
            .ok_or_else(|| "Every element in the JSON array must be an object.".to_string())?;
        for k in obj.keys() {
            header_set.insert(k.clone());
        }
    }

    let headers: Vec<String> = header_set.into_iter().collect();
    let mut rows = Vec::with_capacity(arr.len());

    for item in arr {
        let obj = item.as_object().unwrap();
        let row = headers
            .iter()
            .map(|h| match obj.get(h) {
                None | Some(serde_json::Value::Null) => String::new(),
                Some(serde_json::Value::String(s)) => s.clone(),
                Some(v) => v.to_string(),
            })
            .collect();
        rows.push(row);
    }

    profile_table("json", headers, rows)
}

/// Auto-detect CSV or JSON and profile the dataset.
pub fn profile_auto(input: &str, filename_hint: Option<&str>) -> Result<DatasetProfile, String> {
    let trimmed = input.trim_start();
    let looks_json = filename_hint
        .map(|f| f.to_ascii_lowercase().ends_with(".json"))
        .unwrap_or(false)
        || trimmed.starts_with('[');

    if looks_json {
        profile_json(trimmed)
    } else {
        profile_csv(input)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_messy_csv_accurately() {
        let csv_data = "\
id,signup_date,plan,mrr,active
1,2026-01-05,pro,49.0,true
2,2026-01-06,free,0,false
3,,pro,49.0,true
4,2026-01-08,enterprise,9999.0,true
5,2026-01-09,free,bad_num,false
5,2026-01-09,free,bad_num,false
6,2026-01-10,pro,49.0,true
7,2026-01-11,pro,49.0,true
";
        let prof = profile_csv(csv_data).expect("should profile csv");
        assert_eq!(prof.row_count, 8);
        assert_eq!(prof.column_count, 5);
        assert_eq!(prof.duplicate_rows, 1);

        let mrr = prof.columns.iter().find(|c| c.name == "mrr").unwrap();
        assert_eq!(mrr.inferred_type, InferredType::Float);
        assert_eq!(mrr.type_mismatch_count, 2); // two "bad_num" rows
        assert!(mrr.outlier_count >= 1); // 9999.0 is an outlier

        let dt = prof.columns.iter().find(|c| c.name == "signup_date").unwrap();
        assert_eq!(dt.inferred_type, InferredType::Date);
        assert_eq!(dt.null_count, 1);
    }

    #[test]
    fn profiles_json_array() {
        let json_data = r#"[
            {"user_id": 10, "score": 88.5, "country": "US"},
            {"user_id": 11, "score": 91.0, "country": null},
            {"user_id": 12, "score": 76.5, "country": "DE"}
        ]"#;
        let prof = profile_auto(json_data, Some("events.json")).expect("should profile json");
        assert_eq!(prof.format, "json");
        assert_eq!(prof.row_count, 3);
        assert_eq!(prof.column_count, 3);
        let country = prof.columns.iter().find(|c| c.name == "country").unwrap();
        assert_eq!(country.null_count, 1);
    }
}
