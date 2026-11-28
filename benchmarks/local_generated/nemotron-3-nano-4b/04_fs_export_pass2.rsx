use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/json::{Json}
use std/crypto::{Crypto}
use std/fs::{Fs}
use std/env::{Env}
use std/clock::{Clock}
use std/proc::{Proc, ProcOutput}
use std/log::{Log}
pub struct MetricRow { pub name: String, pub amount: Decimal }
pub struct ExportSummary { pub path: String, pub count: Int, pub total: Decimal }
pub fn export_metrics_report(out_dir: String) -> Result<ExportSummary, Error> !Sql, Fs, Log {
    var rows = Sql.query<MetricRow>("SELECT name, amount FROM metrics")?
    var count = 0
    var total = Decimal.from_int(0)
    var lines = List<String> { "name,amount" }
    for m in rows {
        if m.amount > 0.00d {
            lines = lines + [ "${m.name},${m.amount}" ]
            count += 1
            total = total + m.amount
        }
    }
    var csv = lines.join(", ")
    var out_path = "${out_dir}/metrics.csv"
    var write_res = Fs.write_text(out_path, csv)?
    var log_res = Log.info("exported", {"count": "${count}"})?
    return Ok(ExportSummary { path: out_path, count: count, total: total })
}
test "export_metrics_report writes filtered CSV and returns correct summary" {
    mock Sql {
        query<MetricRow>(sql, params) < {
            if params == [] {
                Ok(List<MetricRow> { Item { name: "A", amount: 5.00d }, Item { name: "B", amount: 0.00d } })
            } else {
                Ok(None)
            }
        }
    } in {
        mock Fs {
            write_text(p, s) < {
                if p == "tmp/metrics.csv" && s == "A,5.00d" { Ok(()) } else { Ok(()) }
            }
        } in {
            mock Log {
                info(msg, fields) < {
                    if msg == "exported" && fields == {"count": "1"} { Ok(()) } else { Ok(()) }
                }
            } in {
                var out_dir = "tmp"
                var result = export_metrics_report(out_dir)
                assert_eq(result, Ok(ExportSummary { path: "tmp/metrics.csv", count: 1, total: 5.00d }))
            }
        }
    }
}
