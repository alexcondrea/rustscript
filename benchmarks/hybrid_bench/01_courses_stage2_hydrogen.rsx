use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/json::{Json}

pub struct CourseRow { pub id: Int, pub code: String, pub credits: Int = 6 }
pub struct CourseTagRow { pub course_id: Int, pub tag: String }
pub struct Course { pub id: Int, pub code: String, pub credits: Int, pub tags: List<String> }

pub fn CoursePage(courses: List<Course>) -> Html {
    <section class="courses">
        <h1>"Courses"</h1>
        <ul>${for c in courses { <li data-code=${c.code}><strong>${c.code}</strong>"${c.credits} credits"</li> }}</ul>
    </section>
}

pub fn list_courses(min_credits: Int = 0) -> Result<List<Course>, Error> !Sql {
    let course_rows = Sql.query<CourseRow>("SELECT id, code, credits FROM course")?;
    let tag_rows = Sql.query<CourseTagRow>("SELECT course_id, tag FROM course_tag")?;
    let tags_by_id = tag_rows.group_by(fn(tr) { tr.course_id });

    var courses: List<Course> = [];
    for row in course_rows {
        if row.credits < min_credits { continue }
        let t_rows = tags_by_id[row.id] ?? [];
        let tags: List<String> = for tr in t_rows { tr.tag };
        courses.push(Course {
            id: row.id,
            code: row.code,
            credits: row.credits,
            tags: tags,
        });
    }
    Ok(courses)
}

pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["courses"]) => {
            let min = Int.parse(req.query["min"] ?? "") ?? 0;
            let courses = list_courses(min)?;
            if req.accepts_html() {
                Ok(Http.html(CoursePage(courses), status: 200))
            } else {
                Ok(Http.json(courses, status: 200))
            }
        }
        (Method::Get, ["courses", raw]) => {
            let Some(id) = Int.parse(raw) else {
                return Ok(Http.bad_request("invalid id"))
            };
            let Some(row) = Sql.query_optional<CourseRow>("SELECT id, code, credits FROM course WHERE id = ?", [id])? else {
                return Ok(Http.not_found())
            };
            let tag_rows = Sql.query<CourseTagRow>("SELECT course_id, tag FROM course_tag WHERE course_id = ?", [id])?;
            let tags: List<String> = for tr in tag_rows { tr.tag };
            Ok(Http.json(Course {
                id: row.id,
                code: row.code,
                credits: row.credits,
                tags: tags,
            }, status: 200))
        }
        _ => Ok(Http.not_found()),
    }
}

test "GET /courses returns HTML or JSON and filters by min credits" {
    mock Sql {
        query(_sql, _params) => {
            if _sql.contains("course_tag") {
                Ok([
                    CourseTagRow { course_id: 1, tag: "intro" },
                    CourseTagRow { course_id: 2, tag: "advanced" }
                ])
            } else {
                Ok([
                    CourseRow { id: 1, code: "CS101", credits: 3 },
                    CourseRow { id: 2, code: "CS401", credits: 4 }
                ])
            }
        }
    } in {
        let req = Request.get("/courses").with_header("Accept", "text/html");
        let res = routes(req)?;
        assert_eq(res.status, 200);
        assert(res.body.contains("CS101"));
        assert(res.body.contains("CS401"));

        let req_min = Request.get("/courses?min=4").with_header("Accept", "text/html");
        let res_min = routes(req_min)?;
        assert_eq(res_min.status, 200);
        assert(!res_min.body.contains("CS101"));
        assert(res_min.body.contains("CS401"));
    }
}

test "GET /courses/:id returns 200, 400, and 404" {
    mock Sql {
        query_optional(_sql, params) => {
            if params == [1] {
                Ok(Some(CourseRow { id: 1, code: "CS101", credits: 3 }))
            } else {
                Ok(None)
            }
        }
        query(_sql, params) => {
            if params == [1] {
                Ok([CourseTagRow { course_id: 1, tag: "intro" }])
            } else {
                Ok([])
            }
        }
    } in {
        let res_ok = routes(Request.get("/courses/1"))?;
        assert_eq(res_ok.status, 200);
        assert(res_ok.body.contains("CS101"));

        let res_bad = routes(Request.get("/courses/abc"))?;
        assert_eq(res_bad.status, 400);

        let res_404 = routes(Request.get("/courses/99"))?;
        assert_eq(res_404.status, 404);
    }
}


