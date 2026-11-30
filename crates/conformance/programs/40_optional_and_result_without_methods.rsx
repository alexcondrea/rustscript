// expect: 1 0 true false true false 7 false true Err("empty")
fn risky() -> Result<Int, String> { Err("boom") }

fn required(head: Int?) -> Result<Int, String> {
    match head { Some(x) => Ok(x), None => Err("empty") }
}

pub fn main() -> String {
    let head: Int? = Some(1)
    let nothing: Int? = None
    let outcome = risky()
    let fallback = match outcome { Ok(x) => x, Err(_) => 7 }
    let succeeded = match outcome { Ok(_) => true, Err(_) => false }
    let failed = match outcome { Ok(_) => false, Err(_) => true }
    "${head ?? 0} ${nothing ?? 0} ${head != None} ${nothing != None} ${nothing == None} ${head == None} ${fallback} ${succeeded} ${failed} ${required(nothing)}"
}
