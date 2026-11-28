# Benchmark Task 04: Filesystem Report Exporter (`!Sql, !Fs, !Log`)

Write a single self-contained RustScript module with:
1. `pub struct MetricRow { pub name: String, pub amount: Decimal }`
2. `pub struct ExportSummary { pub path: String, pub count: Int, pub total: Decimal }`
3. `pub fn export_metrics_report(out_dir: String) -> Result<ExportSummary, Error> !Sql, Fs, Log`:
   - Ensures directory exists with `Fs.create_dir_all(out_dir)?`.
   - Loads `Sql.query<MetricRow>("SELECT name, amount FROM metrics")?`.
   - Builds CSV lines `"name,amount"` followed by `"${m.name},${m.amount}"` for rows with `m.amount > 0.00d` using a `for` expression.
   - Writes `${out_dir}/metrics.csv` via `Fs.write_text(...)`? and logs `Log.info("exported", {"count": "${count}"})`.
   - Returns `Ok(ExportSummary { path: "${out_dir}/metrics.csv", count: count, total: total })`.
4. Inline `test "..."` blocks mocking `Sql`, `Fs`, and `Log` to verify filtered row counts, exact `Decimal` total, CSV content passed to `write_text`, and summary output.
