// expect: ann ann (1) bob
use user::{User}

fn greeting(user: User) -> String {
    user::describe(user)
}

pub fn main() {
    let user = user::find(1)
    let other = user::find(2)
    println("${user.name} ${greeting(user)} ${other.name}")
}
