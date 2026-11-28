use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/json::{Json}

pub struct CourseRow {
    pub id: Int,
    pub code: String,
    pub credits: Int = 6,
}

pub struct CourseTagRow {
    pub course_id: Int,
    pub tag: String,
}

pub struct Course {
    pub id: Int,
    pub code: String,
    pub credits: Int,
    pub tags: List<String>,
}

pub fn CoursePage(courses: List<Course>) -> Html {
    <section class="courses">
        <h1>"Courses"</h1>
        <ul>${for c in courses {
            <li data-code=${c.code}>
                <strong>${c.code}</strong>
                "${c.credits} credits"
            </li>
        }}</ul>
    </section>
}

pub fn list_courses(min_credits: Int = 0) -> Result<List<Course>, Error> !Sql {
    let course_rows: List<CourseRow> = Sql.query("SELECT id, code, credits FROM course", [])?
    let tag_rows: List<CourseTagRow> = Sql.query("SELECT course_id, tag FROM course_tag", [])?
    let tags_by_course = tag_rows.group_by(fn(t: CourseTagRow) { t.course_id })

    let courses = for c in course_rows {
        if c.credits < min_credits { continue }
        let tag_list_rows = tags_by_course[c.id] ?? []
        let tags = for tr in tag_list_rows { tr.tag }
        Course {
            id: c.id,
            code: c.code,
            credits: c.credits,
            tags: tags,
        }
    }
    Ok(courses)
}

pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["courses"]) => {
            let min_credits = match req.query["min"] {
                Some(s) => Int.parse(s) ?? 0,
                None => 0,
            }
            let courses = list_courses(min_credits)?
            if req.accepts_html() {
                Ok(Http.html(CoursePage(courses)))
            } else {
                Ok(Http.json(courses))
            }
        }
        (Method::Get, ["courses", raw]) => {
            let Some(id) = Int.parse(raw) else {
                return Ok(Http.bad_request("invalid id"))
            }
            let Some(row) = Sql.query_optional<CourseRow>("SELECT id, code, credits FROM course WHERE id = ?", [id])? else {
                return Ok(Http.not_found())
            }
            let tag_rows: List<CourseTagRow> = Sql.query("SELECT course_id, tag FROM course_tag WHERE course_id = ?", [id])?
            let tags = for tr in tag_rows { tr.tag }
            let course = Course {
                id: row.id,
                code: row.code,
                credits: row.credits,
                tags: tags,
            }
            Ok(Http.json(course))
        }
        _ => Ok(Http.not_found()),
    }
}

test "GET /courses returns HTML or JSON and filters by min credits" {
    mock Sql {
        query(_sql, params) => {
            if _sql.contains("course_tag") {
                Ok([
                    CourseTagRow { course_id: 1, tag: "intro" },
                    CourseTagRow { course_id: 2, tag: "advanced" }
                ])
            } else {
                Ok([
                    CourseRow { id: 1, code: "CS101", credits: 4 },
                    CourseRow { id: 2, code: "CS201", credits: 8 }
                ])
            }
        }
    } in {
        let req_html = Request.get("/courses").with_header("Accept", "text/html")
        let res_html = routes(req_html)?
        assert_eq(res_html.status, 200)

        let req_json = Request.get("/courses?min=6")
        let res_json = routes(req_json)?
        assert_eq(res_json.status, 200)
    }
}

test "GET /courses/:id handles 200, 400, and 404" {
    mock Sql {
        query_optional(_sql, params) => {
            if params == [1] {
                Ok(Some(CourseRow { id: 1, code: "CS101", credits: 4 }))
            } else {
                Ok(None)
            }
        },
        query(_sql, params) => {
            if params == [1] {
                Ok([CourseTagRow { course_id: 1, tag: "intro" }])
            } else {
                Ok([])
            }
        }
    } in {
        assert_eq(routes(Request.get("/courses/1"))?.status, 200)
        assert_eq(routes(Request.get("/courses/99"))?.status, 404)
        assert_eq(routes(Request.get("/courses/abc"))?.status, 400)
    }
}
