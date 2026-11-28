use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/json::Json
use std/fs::Fs
use std/env::Env
use std/proc::Proc
use std/log::Log

pub struct CourseRow { pub id: Int, pub code: String, pub credits: Int = 6 }
pub struct CourseTagRow { pub course_id: Int, pub tag: String }
pub struct Course { pub id: Int, pub code: String, pub credits: Int, pub tags: List<String> }

impl Course {
    pub fn subtotal(self) -> Int { self.credits }
}

pub fn CoursePage(courses: List<Course>) -> Html {
    <section class="courses">
        <h1>"Courses"</h1>
        <ul>${for c in courses { <li data-code=${c.code}><strong>${c.code}</strong>"${c.credits} credits</li> }}</ul>
    </section>
}

pub fn list_courses(min_credits: Int = 0) -> Result<List<Course>, Error> !Sql {
    let rows = Sql.query_optional<CourseRow>("SELECT id, code, credits FROM course")?;
    let tags_by_id = Sql.query_optional<CourseTagRow>("SELECT course_id, tag FROM course_tag").group_by(|r| r.course_id);
    
    let mut courses: List<Course> = [];
    for row in rows {
        let mut tags: List<String> = [];
        if Some(tags) = tags_by_id.get(row.id) { tags.extend(tags) }
        
        if row.credits < min_credits { continue }
        
        let course = Course { id: row.id, code: row.code, credits: row.credits, tags };
        courses.push(course);
    }
    
    Ok(courses)
}

pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.path.segments) {
        (Method::Get, ["courses"]) => {
            let min = if Some(min_str) = req.query.get("min") { Int.parse(min_str) } else { 0 };
            let courses = list_courses(min)?;
            
            if req.accepts_html() {
                Ok(Http.html(CoursePage(courses), status: 200))
            } else {
                Ok(Http.json(Json.encode(courses), status: 200))
            }
        }
        (Method::Get, ["courses", id_str]) => {
            let Some(id) = Int.parse(id_str) else { return Ok(Http.bad_request("invalid id")) };
            
            if !Sql.query_optional<CourseRow>("SELECT * FROM course WHERE id = ?", [id]).is_ok() {
                return Ok(Http.not_found());
            }
            
            let row = Sql.query_optional<CourseRow>("SELECT * FROM course WHERE id = ?", [id])?;
            let tags_by_id = Sql.query_optional<CourseTagRow>("SELECT course_id, tag FROM course_tag").group_by(|r| r.course_id);
            
            let mut tags: List<String> = [];
            if Some(tags) = tags_by_id.get(row.id) { tags.extend(tags) }
            
            Ok(Http.json(Json.encode(Course {
                id: row.id,
                code: row.code,
                credits: row.credits,
                tags: tags
            }), status: 200))
        }
        _ => Ok(Http.not_found()),
    }
}

test "GET /courses returns HTML with filtered courses" {
    mock Sql {
        query_optional(_sql, params) => {
            if params == [1] { Ok(Some(CourseRow { id: 1, code: "CS101", credits: 3 })) } else { Ok(None) }
        }
        query_optional<CourseTagRow>("SELECT course_id, tag FROM course_tag") => {
            if params == [1] { Ok(Some(CourseTagRow { course_id: 1, tag: "intro" })) } else { Ok([]) }
        }
    } in {
        let req = Request.get("/courses");
        assert_eq(routes(req)?.status, 200);
        assert!(routes(req)?.body.contains("CS101"));
        assert!(routes(req)?.body.contains("3 credits"));
        
        let req_min = Request.get("/courses?min=4");
        assert_eq(routes(req_min)?.status, 200);
        assert!(routes(req_min)?.body.is_empty());
    }
}

test "GET /courses/:id returns JSON Course" {
    mock Sql {
        query_optional(_sql, params) => Ok(Some(CourseRow { id: 1, code: "CS101", credits: 3 }))
    } in {
        let req = Request.get("/courses/1");
        assert_eq(routes(req)?.status, 200);
        assert!(routes(req)?.body.contains("id": 1));
        assert!(routes(req)?.body.contains("code": "CS101"));
        
        let req_bad = Request.get("/courses/abc");
        assert_eq(routes(req_bad)?.status, 400);
    }
}

test "GET /courses/:id returns 404 if missing" {
    mock Sql {
        query_optional(_sql, params) => Ok(None)
    } in {
        let req = Request.get("/courses/9");
        assert_eq(routes(req)?.status, 404);
    }
}
