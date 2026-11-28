use std/sql::{Sql}
use std/http::{Http, Method, Request, Response, Error}
use std/json::{Json}
use std/crypto::{Crypto}
use std/fs::{Fs}
use std/env::{Env}
use std/clock::{Clock}
use std/proc::{Proc}
use std/log::{Log}

pub struct CourseRow { pub id: Int, pub code: String, pub credits: Int = 6 }
pub struct CourseTagRow { pub course_id: Int, pub tag: String }
pub struct Course { pub id: Int, pub code: String, pub credits: Int, pub tags: List<String> }

impl Course {
    pub fn new(id: Int, code: String, credits: Int) -> Course {
        Course { id, code, credits, tags: List::new() }
    }
}

pub fn CoursePage(courses: List<Course>) -> Html {
    <section class="courses">
        <h1>"Courses"</h1>
        <ul>${for c in courses { <li data-code=${c.code}><strong>${c.code}</strong>"${c.credits} credits"</li> }}</ul>
    </section>
}

pub fn list_courses(min_credits: Int = 0) -> Result<List<Course>, Error> !Sql {
    let courses = Sql.query<CourseRow>("SELECT id, code, credits FROM course")?;
    let tags = Sql.query<CourseTagRow>("SELECT course_id, tag FROM course_tag")?;
    let mut course_map: Map<Int, Course> = Map::new();
    for tag in tags {
        course_map.entry(tag.course_id).or_insert_with(|| Course::new(tag.course_id, "", 0)).tags.push(tag.tag);
    }
    let mut courses: List<Course> = List::new();
    for course in courses {
        if course.credits >= min_credits {
            courses.push(Course::new(course.id, course.code, course.credits, course_map.get(&course.id).unwrap_or(&List::new()).clone()));
        }
    }
    Ok(courses)
}

pub fn routes(req: Request) -> Result<Response, Error> !Sql {
    match (req.method, req.segments) {
        (Method::Get, ["courses"]) => {
            let min_credits = req.query.get("min").and_then(|s| Int.parse(s)).unwrap_or(0);
            let courses = list_courses(min_credits)?;
            if req.accepts_html() {
                Ok(Http.html(CoursePage(courses)))
            } else {
                Ok(Http.json(courses))
            }
        }
        (Method::Get, ["courses", raw]) => {
            let Some(id) = Int.parse(raw) else { return Ok(Http.bad_request("bad id")) };
            let Some(course) = Sql.query_optional<CourseRow>("SELECT id, code, credits FROM course WHERE id = ?", [id])? else {
                return Ok(Http.not_found())
            };
            Ok(Http.json(course))
        }
        _ => Ok(Http.not_found()),
    }
}

test "GET /courses returns 200 and 404 deterministically" {
    mock Sql {
        query_optional(_sql, params) => {
            if params == [1] { Ok(Some(CourseRow { id: 1, code: "CS101", credits: 6 })) } else { Ok(None) }
        }
        query(_sql, params) => {
            if params == [] { Ok(List::from([CourseRow { id: 1, code: "CS101", credits: 6 }, CourseRow { id: 2, code: "MATH101", credits: 4 }])) } else { Ok(List::new()) }
        }
    } in {
        assert_eq!(routes(Request.get("/courses"))?.status, 200);
        assert_eq!(routes(Request.get("/courses/1"))?.status, 200);
        assert_eq!(routes(Request.get("/courses/3"))?.status, 404);
    }
}

test "GET /courses?min=4 returns 200 and 404 deterministically" {
    mock Sql {
        query_optional(_sql, params) => {
            if params == [1] { Ok(Some(CourseRow { id: 1, code: "CS101", credits: 6 })) } else { Ok(None) }
        }
        query(_sql, params) => {
            if params == [] { Ok(List::from([CourseRow { id: 1, code: "CS101", credits: 6 }, CourseRow { id: 2, code: "MATH101", credits: 4 }])) } else { Ok(List::new()) }
        }
    } in {
        assert_eq!(routes(Request.get("/courses?min=4"))?.status, 200);
        assert_eq!(routes(Request.get("/courses?min=5"))?.status, 404);
    }
}
