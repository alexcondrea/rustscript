use std/sql::{Sql}
use std/fs::{Fs}
use std/log::{Log}

pub struct MetricRow { pub name: String, pub amount: Decimal }
pub struct ExportSummary { pub path: String, pub count: Int, pub total: Decimal }

pub fn export_metrics_report(out_dir: String) -> Result<ExportSummary, Error> !Sql, Fs, Log {
    Fs.create_dir_all(out_dir)?
    let rows = Sql.query<MetricRow>("SELECT name, amount FROM metrics")?
    var count = 0
    var total = Decimal.from_int(0)
    let lines: List<String> = for m in rows {
        if m.amount <= 0.00d { continue }
        count += 1
        total += m.amount
        "${m.name},${m.amount}"
    }
    let csv_content = "name,amount\n" + lines.join("\n")
    Fs.write_text("${out_dir}/metrics.csv", csv_content)?
    Log.info("exported", {"count": "${count}"})
    Ok(ExportSummary {
        path: "${out_dir}/metrics.csv",
        count: count,
        total: total
    })
}

test "export_metrics_report filters rows and writes CSV correctly" {
    mock Sql {
        query(_sql, _params) => {
            Ok([
                MetricRow { name: "A", amount: 5.00d },
                MetricRow { name: "B", amount: 0.00d }
            ])
        }
    } in {
        mock Fs {
            create_dir_all(_p) => Ok(())
            write_text(_p, s) => {
                assert_eq(s, "name,amount\nA,5.00")
                Ok(())
            }
        } in {
            mock Log {
                info(_msg, _fields) => {}
            } in {
                let summary = export_metrics_report("tmp")?
                assert_eq(summary.path, "tmp/metrics.csv")
                assert_eq(summary.count, 1)
                assert_eq(summary.total, Decimal.from_int(5))
            }
        }
    }
}
