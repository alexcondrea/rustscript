pub struct User {
    pub id: Int,
    pub name: String,
}

pub fn find(id: Int) -> User {
    if id == 1 {
        User { id: id, name: "ann" }
    } else {
        User { id: id, name: "bob" }
    }
}

pub fn describe(user: User) -> String {
    "${user.name} (${user.id})"
}
