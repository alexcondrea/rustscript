// Milestone 1 End-to-End Demo (`rsc check`, `rsc test`, `rsc run`)
// Demonstrates structs, defaults, spread, CoW `var` + `mut self`, `Decimal`,
// `for` list comprehensions, `let ... else`, `?`, `<Html>`, and `mock Sql`.

use std/json
use std/list
use std/text

pub capability Sql {
    fn query<T>(sql: String, params: List<Int> = []) -> Result<List<T>, String>
    fn query_optional<T>(sql: String, params: List<Int> = []) -> Result<T?, String>
}

const DEFAULT_YEARS: Int = 3

pub struct DegreeRow {
    pub id: Int,
    pub code: String,
    pub tuition: Decimal = 0.00d,
    pub years: Int = DEFAULT_YEARS,
}

pub struct DegreeLabelRow {
    pub degree_id: Int,
    pub lang: String,
    pub label: String,
}

pub struct Degree {
    pub id: Int,
    pub code: String,
    pub tuition: Decimal,
    pub years: Int,
    pub labels: Map<String, String>,
}

impl Degree {
    pub fn badge(self) -> String {
        "${self.code} (${self.years}y · $${self.tuition})"
    }

    pub fn add_honors_year(mut self, surcharge: Decimal) {
        self.years += 1
        self.tuition = self.tuition + surcharge
    }
}

pub enum LookupStatus {
    Found { degree: Degree },
    InvalidId { raw: String },
    Missing { id: Int },
}

pub fn DegreeCatalog(degrees: List<Degree>, lang: String) -> Html {
    <section class="catalog">
        <h1>"University Degrees"</h1>
        <ul class="grid">
            ${for d in degrees {
                let title = d.labels[lang] ?? d.labels["en"] ?? d.code
                <li data-id=${"${d.id}"}>
                    <strong>${title}</strong>
                    <span>${d.badge()}</span>
                </li>
            }}
        </ul>
    </section>
}

pub fn list_degrees(min_years: Int = DEFAULT_YEARS) -> Result<List<Degree>, String> !Sql {
    let rows = Sql.query<DegreeRow>(
        """
        SELECT id, code, tuition, years
        FROM degree
        ORDER BY id ASC
        """,
    )?
    let label_rows = Sql.query<DegreeLabelRow>(
        """
        SELECT degree_id, lang, label
        FROM degree_label
        """,
    )?

    let by_degree = label_rows.group_by(fn(r) { r.degree_id })

    let joined = for row in rows {
        if row.years < min_years { continue }
        var labels: Map<String, String> = {}
        for item in by_degree[row.id] ?? [] {
            labels[item.lang] = item.label
        }
        Degree {
            id: row.id,
            code: row.code,
            tuition: row.tuition,
            years: row.years,
            labels: labels,
        }
    }
    Ok(joined)
}

pub fn find_degree(raw_id: String) -> Result<LookupStatus, String> !Sql {
    let Some(id) = Int.parse(raw_id) else {
        return Ok(LookupStatus::InvalidId { raw: raw_id })
    }

    let Some(row) = Sql.query_optional<DegreeRow>(
        "SELECT id, code, tuition, years FROM degree WHERE id = ?",
        [id],
    )? else {
        return Ok(LookupStatus::Missing { id: id })
    }

    let label_rows = Sql.query<DegreeLabelRow>(
        "SELECT degree_id, lang, label FROM degree_label WHERE degree_id = ?",
        [id],
    )?

    var labels: Map<String, String> = {}
    for item in label_rows {
        labels[item.lang] = item.label
    }

    Ok(LookupStatus::Found {
        degree: Degree {
            id: row.id,
            code: row.code,
            tuition: row.tuition,
            years: row.years,
            labels: labels,
        },
    })
}

pub fn main() {
    let base = Degree {
        id: 1,
        code: "BSC-CS",
        tuition: 1200.50d,
        years: 3,
        labels: {"en": "Computer Science", "ro": "Informatică"},
    }
    var honors = base
    honors.add_honors_year(300.25d)

    let html = DegreeCatalog([base, honors], "ro").render()
    println(html)
}

test "joins degrees & labels in code and preserves CoW value semantics" {
    mock Sql {
        query(sql, _params) => {
            if sql.contains("FROM degree_label") {
                Ok([
                    DegreeLabelRow { degree_id: 1, lang: "en", label: "Computer Science" },
                    DegreeLabelRow { degree_id: 1, lang: "ro", label: "Informatică" },
                    DegreeLabelRow { degree_id: 2, lang: "en", label: "Master of AI" },
                ])
            } else {
                Ok([
                    DegreeRow { id: 1, code: "BSC-CS", tuition: 1000.10d, years: 3 },
                    DegreeRow { id: 2, code: "MSC-AI", tuition: 2000.20d, years: 2 },
                ])
            }
        }
        query_optional(_sql, params) => {
            if params == [1] {
                Ok(Some(DegreeRow { id: 1, code: "BSC-CS", tuition: 1000.10d, years: 3 }))
            } else {
                Ok(None)
            }
        }
    } in {
        let all = list_degrees(2)?
        assert_eq(all.len(), 2)

        let three_year = list_degrees()?
        assert_eq(three_year.len(), 1)

        let first = three_year[0] ?? Degree { id: 0, code: "", tuition: 0d, years: 0, labels: {} }
        var upgraded = first
        upgraded.add_honors_year(0.20d)
        assert_eq(first.years, 3)
        assert_eq(upgraded.years, 4)
        assert_eq(upgraded.tuition, 1000.30d)

        let status = find_degree("bad")?
        assert_eq(json::encode(status), "{\"type\":\"InvalidId\",\"raw\":\"bad\"}")

        let missing = find_degree("99")?
        assert_eq(json::encode(missing), "{\"type\":\"Missing\",\"id\":99}")
    }
}
