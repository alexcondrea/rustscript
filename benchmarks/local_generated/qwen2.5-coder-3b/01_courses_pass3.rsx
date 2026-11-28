```rust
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
        course_map.entry(tag.course_id).or_insert_with(|| Course::new(tag.course_id, "", 0
