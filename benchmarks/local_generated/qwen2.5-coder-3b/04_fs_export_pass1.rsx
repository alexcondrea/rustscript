pub struct MetricRow { pub name: String, pub amount: Decimal }
pub struct ExportSummary { pub path: String, pub count: Int, pub total: Decimal }

pub fn export_metrics_report(out_dir: String) -> Result<ExportSummary, Error> !Sql, Fs, Log {
    Fs.create_dir_all(out_dir)?;
    let rows: List<MetricRow> = Sql.query("SELECT name, amount FROM metrics")?;
    let mut count = 0;
    let mut total = Decimal::from_int(0);
    let mut lines = List::new();
    for row in rows {
        if row.amount > 0.00d {
            count += 1;
            total += row.amount;
            lines.push("${row.name},${row.amount}");
        }
    }
    Fs.write_text("${out_dir}/metrics.csv", lines.join("\n"))?;
    Log.info("exported", {"count": count});
    Ok(ExportSummary { path: "${out_dir}/metrics.csv", count, total })
}

test "export_metrics_report writes CSV and logs summary" {
    mock Sql {
        query(_sql) => Ok([MetricRow { name: "A", amount: 10.00d }, MetricRow { name: "B", amount: 20.00d }].to_list()),
    } in {
        mock Fs {
            write_text(_path, _content) => Ok(()),
        } in {
            mock Log {
                info(_msg, _fields) => Ok(()),
            } in {
                let summary = export_metrics_report("test_dir")?;
                assert_eq!(summary.path, "test_dir/metrics.csv");
                assert_eq!(summary.count, 2);
                assert_eq!(summary.total, 30.00d);
            }
        }
    }
}
