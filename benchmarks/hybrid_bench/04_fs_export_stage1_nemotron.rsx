use std/sql::{Sql}
use std/fs::{Fs}
use std/log::{Log}

pub struct MetricRow { pub name: String, pub amount: Decimal }
pub struct ExportSummary { pub path: String, pub count: Int, pub total: Decimal }

pub fn export_metrics_report(out_dir: String) -> Result<ExportSummary, Error> !Sql, Fs, Log {
    Fs.create_dir_all(out_dir)?;
    let rows = Sql.query<MetricRow>("SELECT name, amount FROM metrics")?;
    var count = 0
    var total = Decimal.from_int(0)
    for m in rows {
        if m.amount > 0.00d {
            count += 1
            total += m.amount
        }
    }
    Fs.write_text("${out_dir}/metrics.csv", "${for m in rows { ${m.name},${m.amount} } }")?;
    Log.info("exported", {"count": "${count}"});
    Ok(ExportSummary {
        path: "${out_dir}/metrics.csv",
        count,
        total
    })
}

test "GET /items/:id returns 200 and 404 deterministically" {
    mock Sql {
        query_optional(_sql, params) => {
            if params == [1] { Ok(Some(Item { sku: "A1", price: 10.00d })) } else { Ok(None) }
        }
    } in {
        assert_eq(routes(Request.get("/items/1"))?.status, 200)
        assert_eq(routes(Request.get("/items/9"))?.status, 404)
    }
}

test "export_metrics_report filters rows and writes CSV correctly" {
    mock Sql {
        query_optional(sql, params) => {
            if sql == "SELECT name, amount FROM metrics" && params == [1] { Ok(Some(MetricRow { name: "A", amount: 5.00d })) } else { Ok(None) }
        }
    } in {
        mock Fs {
            create_dir_all(p) => {}
            write_text(p, s) => assert_eq(s, "${for m in rows { ${m.name},${m.amount} } }")
        } in {
            assert_eq(export_metrics_report("tmp").path, "tmp/metrics.csv")
            assert_eq(export_metrics_report("tmp").count, 1)
            assert_eq(export_metrics_report("tmp").total, Decimal.from_int(5))
        }
    }
}
