# Benchmark Task 01: Course Catalog & Tags Service (`!Sql` + `<Html>` + `Http`)

Write a single self-contained RustScript module with:
1. `pub struct CourseRow { pub id: Int, pub code: String, pub credits: Int = 6 }`
2. `pub struct CourseTagRow { pub course_id: Int, pub tag: String }`
3. `pub struct Course { pub id: Int, pub code: String, pub credits: Int, pub tags: List<String> }`
4. `pub fn CoursePage(courses: List<Course>) -> Html` rendering `<section class="courses">` with `<h1>"Courses"</h1>` and a `<ul>` of `<li data-code=${c.code}><strong>${c.code}</strong>"${c.credits} credits"</li>`.
5. `pub fn list_courses(min_credits: Int = 0) -> Result<List<Course>, Error> !Sql` querying `SELECT id, code, credits FROM course` and `SELECT course_id, tag FROM course_tag`, joining tags in code with `.group_by(...)` and a `for` expression skipping courses below `min_credits`.
6. `pub fn routes(req: Request) -> Result<Response, Error> !Sql`:
   - `GET /courses`: filters by optional `req.query["min"]` (`Int.parse`), returns `Http.html(CoursePage(...))` if `req.accepts_html()`, otherwise `Http.json(...)`.
   - `GET /courses/:id`: returns `400` if `:id` isn't a valid `Int`, `404` if missing from `Sql.query_optional<CourseRow>`, or `200` JSON `Course`.
7. At least 2 `test "..."` blocks using `mock Sql { ... } in { ... }` verifying HTML output, JSON filtering, 200, 400, and 404 responses.
