# Rust Data Quality & Schema Profiler

A fast, zero-Python **Rust (`Axum`)** web application, REST API, and CLI tool that profiles messy **CSV** and **JSON** datasets in milliseconds.

## Features
- **Automatic Type Inference:** Detects `Integer`, `Float`, `Boolean`, `Date`, `String`, and `Empty` columns—and flags mixed-type cells (`type_mismatch_count`).
- **Anomaly & Outlier Detection:** Identifies duplicate rows, high null rates, constant columns, and IQR-based numeric outliers.
- **Data Quality Score (0–100):** Summarizes completeness, schema consistency, and uniqueness at a glance.
- **Web UI + REST API + CLI:**
  - Drag-and-drop web UI with 1-click sample messy datasets and JSON/Markdown report export.
  - `POST /api/profile` (multipart upload) & `POST /api/profile/text` (raw JSON/CSV).
  - `profiler-cli` binary for terminal pipelines.

## Run Locally
```bash
# Run unit tests
cargo test

# Start the Web App + API (http://localhost:8080)
cargo run --bin profiler-web

# Or run the CLI on any CSV/JSON file
cargo run --bin profiler-cli -- path/to/data.csv
```

## Deploy (Docker / Render)
Includes a multi-stage `Dockerfile` that compiles `profiler-web` into a minimal Debian runtime image and binds to `$PORT` automatically.
