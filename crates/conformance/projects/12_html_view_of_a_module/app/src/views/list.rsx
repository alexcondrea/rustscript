fn row(text: String) -> Html {
    <li>${text}</li>
}

pub fn list(items: List<String>) -> Html {
    <ul>${for item in items { row(item) }}</ul>
}
