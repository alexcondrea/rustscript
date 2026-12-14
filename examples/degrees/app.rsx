use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/json
use std/list
use std/text

pub struct DegreeRow {
    pub id: Int,
    pub code: String,
    pub years: Int = 3,
}

pub struct DegreeLabelRow {
    pub degree_id: Int,
    pub lang: String,
    pub label: String,
}

pub struct Degree {
    pub id: Int,
    pub code: String,
    pub years: Int,
    pub labels: Map<String, String>,
}

pub struct CountRow {
    pub count: Int?,
}

fn create_tables() -> Result<(), Error> !Sql {
    Sql.execute(
        """
        CREATE TABLE IF NOT EXISTS degree (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            code TEXT NOT NULL,
            years INTEGER NOT NULL DEFAULT 3
        )
        """,
    )?

    Sql.execute(
        """
        CREATE TABLE IF NOT EXISTS degree_label (
            degree_id INTEGER NOT NULL,
            lang TEXT NOT NULL,
            label TEXT NOT NULL
        )
        """,
    )?

    let count_rows = Sql.query<CountRow>(
        "SELECT COUNT(*) as count FROM degree",
    )?
    let count = count_rows[0]?.count ?? 0

    if count == 0 {
        Sql.execute(
            "INSERT INTO degree (id, code, years) VALUES (1, 'BSC-CS', 3), (2, 'MSC-AI', 2), (3, 'PHD-ML', 4)",
        )?
        Sql.execute(
            """
            INSERT INTO degree_label (degree_id, lang, label) VALUES
            (1, 'en', 'Computer Science'),
            (1, 'ro', 'Informatică'),
            (2, 'en', 'Master of Artificial Intelligence'),
            (2, 'ro', 'Master în Inteligență Artificială'),
            (3, 'en', 'PhD in Machine Learning'),
            (3, 'ro', 'Doctorat în Învățare Automată')
            """,
        )?
    }

    Ok(())
}

pub fn DegreeList(degrees: List<Degree>, lang: String) -> Html {
    <section class="degrees">
        <h1>"University Degrees"</h1>
        <ul class="grid">
            ${for d in degrees {
                let title = d.labels[lang] ?? d.labels["en"] ?? d.code
                <li data-id=${"${d.id}"}>
                    <strong>${title}</strong>
                    <span>"${d.code} · ${d.years} years"</span>
                </li>
            }}
        </ul>
    </section>
}

fn load_all_degrees() -> Result<List<Degree>, Error> !Sql {
    let rows = Sql.query<DegreeRow>(
        """
        SELECT id, code, years
        FROM degree
        ORDER BY code ASC
        """,
    )?

    let label_rows = Sql.query<DegreeLabelRow>(
        """
        SELECT degree_id, lang, label
        FROM degree_label
        """,
    )?

    let by_degree = label_rows.group_by(fn(r) { r.degree_id })

    let degrees = for row in rows {
        var labels: Map<String, String> = {}
        for item in by_degree[row.id] ?? [] {
            labels[item.lang] = item.label
        }
        Degree {
            id: row.id,
            code: row.code,
            years: row.years,
            labels: labels,
        }
    }

    Ok(degrees)
}

fn load_degree_by_id(id: Int) -> Result<Degree?, Error> !Sql {
    let Some(row) = Sql.query_optional<DegreeRow>(
        "SELECT id, code, years FROM degree WHERE id = ?",
        [id],
    )? else {
        return Ok(None)
    }

    let label_rows = Sql.query<DegreeLabelRow>(
        "SELECT degree_id, lang, label FROM degree_label WHERE degree_id = ?",
        [id],
    )?

    var labels: Map<String, String> = {}
    for item in label_rows {
        labels[item.lang] = item.label
    }

    Ok(Some(Degree {
        id: row.id,
        code: row.code,
        years: row.years,
        labels: labels,
    }))
}

pub fn main() -> Result<(), Error> !Sql, !Http {
    create_tables()?
    Http.serve(routes)
}

pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["degrees"]) => {
            let degrees = load_all_degrees()?
            let lang = req.query["lang"] ?? "en"

            if req.accepts_html() {
                Ok(http::html(DegreeList(degrees, lang)))
            } else {
                Ok(http::json(degrees))
            }
        }

        (Method::Get, ["degrees", raw_id]) => {
            let Some(id) = Int.parse(raw_id) else {
                return Ok(http::bad_request("Invalid degree id: ${raw_id}"))
            }

            let Some(degree) = load_degree_by_id(id)? else {
                return Ok(http::not_found("Degree ${id} not found"))
            }

            Ok(http::json(degree))
        }

        (Method::Post, ["degrees"]) => {
            let Ok(new_deg) = json::decode<DegreeRow>(req.body) else {
                return Ok(http::bad_request("Invalid degree JSON payload"))
            }
            Sql.execute(
                "INSERT INTO degree (code, years) VALUES (?, ?)",
                [new_deg.code, new_deg.years],
            )?
            Ok(http::json(new_deg, 201))
        }

        _ => Ok(http::not_found("Not found")),
    }
}

test "GET /degrees after the tables are created" {
    mock Sql {
        execute(_sql, _params) => {
            Ok(1)
        }
        query(sql, _params) => {
            if sql.contains("COUNT") {
                Ok([CountRow { count: Some(0) }])
            } else if sql.contains("FROM degree_label") {
                Ok([
                    DegreeLabelRow { degree_id: 1, lang: "en", label: "Computer Science" },
                    DegreeLabelRow { degree_id: 1, lang: "ro", label: "Informatică" },
                ])
            } else {
                Ok([
                    DegreeRow { id: 1, code: "BSC-CS", years: 3 },
                ])
            }
        }
        query_optional(_sql, params) => {
            if params == [1] {
                Ok(Some(DegreeRow { id: 1, code: "BSC-CS", years: 3 }))
            } else {
                Ok(None)
            }
        }
    } in {
        create_tables()?
        let list_res = routes(Request.get("/degrees?lang=ro").with_header("Accept", "text/html"))?
        assert_eq(list_res.status, 200)
        assert(list_res.body_text().contains("Informatică"))

        let one_res = routes(Request.get("/degrees/1"))?
        assert_eq(one_res.status, 200)

        let missing = routes(Request.get("/degrees/999"))?
        assert_eq(missing.status, 404)

        let bad = routes(Request.get("/degrees/not-an-int"))?
        assert_eq(bad.status, 400)
    }
}
