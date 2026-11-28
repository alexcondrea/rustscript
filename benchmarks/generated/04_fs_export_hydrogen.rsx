use std/sql::{Sql}
use std/fs::{Fs}
use std/log::{Log}

pub struct MetricRow {
    pub name: String,
    pub amount: Decimal,
}

pub struct ExportSummary {
    pub path: String,
    pub count: Int,
    pub total: Decimal,
}

pub fn export_metrics_report(out_dir: String) -> Result<ExportSummary, Error> !Sql, !Fs, !Log {
    Fs.create_dir_all(out_dir.clone())?;
    let rows = Sql.query<MetricRow>("SELECT name, amount FROM metrics", [])?;
    
    let positive_rows = for m in rows {
        if m.amount <= 0.00d { continue }
        m
    };
    
    let count = positive_rows.len();
    let total = positive_rows.map(fn(m) { m.amount }).sum();
    
    var csv_content = "name,amount";
    for m in positive_rows {
        csv_content = "${csv_content}\n${m.name},${m.amount}";
    }
    
    let path = "${out_dir}/metrics.csv";
    Fs.write_text(path, csv_content)?;
    Log.info("exported", {"count": "${count}"});
    
    Ok(ExportSummary {
        path: path,
        count: count,
        total: total,
    })
}

test "export_metrics_report filters positive amounts, calculates total, writes csv and logs" {
    mock Sql {
        query(_sql, _params) => {
            Ok([
                MetricRow { name: "Alpha", amount: 10.50d },
                MetricRow { name: "Beta", amount: 0.00d },
                MetricRow { name: "Gamma", amount: -2.50d },
                MetricRow { name: "Delta", amount: 20.00d }
            ])
        }
    }, Fs {
        create_dir_all(dir) => {
            assert_eq(dir, "/tmp/reports");
            Ok(())
        },
        write_text(path, content) => {
            assert_eq(path, "/tmp/reports/metrics.csv");
            assert_eq(content, "name,amount\nAlpha,10.50\nDelta,20.00");
            Ok(())
        }
    }, Log {
        info(msg, fields) => {
            assert_eq(msg, "exported");
            assert_eq(fields["count"], Some("2"));
        }
    } in {
        let summary = export_metrics_report("/tmp/reports")?;
        assert_eq(summary.path, "/tmp/reports/metrics.csv");
        assert_eq(summary.count, 2);
        assert_eq(summary.total, 30.50d);
    }
}
