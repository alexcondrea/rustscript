//! `http::store_cookies` and `http::cookie_header`: which cookies a jar
//! keeps and sends back, as RFC 6265 has it.

use rsc_conformance::run_source;

/// The `cookie` header for `url` at `now_ms` after every `(url, set-cookie
/// values, at)` of `answers` was stored, in order.
fn header_after(answers: &[(&str, &[&str], i64)], url: &str, now_ms: i64) -> String {
    let mut steps = String::new();
    for (from, set_cookies, at) in answers {
        let list = set_cookies
            .iter()
            .map(|value| format!("{value:?}"))
            .collect::<Vec<_>>()
            .join(", ");
        steps.push_str(&format!(
            "    jar = http::store_cookies(jar, {from:?}, Response {{ set_cookies: [{list}] }}, {at})\n"
        ));
    }
    run_source(&format!(
        r#"
use std/http::{{Response, CookieJar}}

pub fn main() {{
    var jar = CookieJar {{}}
{steps}    println("[${{http::cookie_header(jar, {url:?}, {now_ms})}}]")
}}
"#
    ))
    .unwrap()
}

#[test]
fn cookie_without_domain_goes_back_to_its_host() {
    assert_eq!(
        header_after(
            &[("https://example.com/", &["id=1"], 0)],
            "https://example.com/x",
            1
        ),
        "[id=1]"
    );
}

#[test]
fn cookie_without_domain_stays_away_from_subdomains() {
    assert_eq!(
        header_after(
            &[("https://example.com/", &["id=1"], 0)],
            "https://www.example.com/",
            1
        ),
        "[]"
    );
}

#[test]
fn cookie_with_domain_goes_to_its_subdomains() {
    assert_eq!(
        header_after(
            &[("https://example.com/", &["id=1; Domain=.Example.com"], 0)],
            "https://api.example.com/",
            1
        ),
        "[id=1]"
    );
}

#[test]
fn cookie_for_a_domain_the_host_is_not_in_is_refused() {
    assert_eq!(
        header_after(
            &[("https://example.com/", &["id=1; Domain=other.com"], 0)],
            "https://other.com/",
            1
        ),
        "[]"
    );
}

#[test]
fn cookie_without_path_is_scoped_to_the_folder_of_its_url() {
    let answers: &[(&str, &[&str], i64)] = &[("http://example.com/app/login", &["id=1"], 0)];

    assert_eq!(
        (
            header_after(answers, "http://example.com/app/home", 1),
            header_after(answers, "http://example.com/other", 1)
        ),
        ("[id=1]".into(), "[]".into())
    );
}

#[test]
fn cookie_path_matches_only_whole_segments() {
    let answers: &[(&str, &[&str], i64)] = &[("http://example.com/", &["id=1; Path=/docs"], 0)];

    assert_eq!(
        (
            header_after(answers, "http://example.com/docs/a", 1),
            header_after(answers, "http://example.com/docsx", 1)
        ),
        ("[id=1]".into(), "[]".into())
    );
}

#[test]
fn cookie_with_max_age_expires_after_it() {
    let answers: &[(&str, &[&str], i64)] = &[("http://example.com/", &["id=1; Max-Age=10"], 0)];

    assert_eq!(
        (
            header_after(answers, "http://example.com/", 9_999),
            header_after(answers, "http://example.com/", 10_000)
        ),
        ("[id=1]".into(), "[]".into())
    );
}

#[test]
fn cookie_with_expires_expires_at_that_date() {
    let answers: &[(&str, &[&str], i64)] = &[(
        "http://example.com/",
        &["id=1; Expires=Wed, 09 Jun 2021 10:18:14 GMT"],
        0,
    )];

    assert_eq!(
        (
            header_after(answers, "http://example.com/", 1_623_233_893_999),
            header_after(answers, "http://example.com/", 1_623_233_894_000)
        ),
        ("[id=1]".into(), "[]".into())
    );
}

#[test]
fn max_age_wins_over_expires() {
    assert_eq!(
        header_after(
            &[(
                "http://example.com/",
                &["id=1; Expires=Thu, 01 Jan 1970 00:00:01 GMT; Max-Age=60"],
                0
            )],
            "http://example.com/",
            30_000
        ),
        "[id=1]"
    );
}

#[test]
fn expired_cookie_removes_the_one_it_replaces() {
    assert_eq!(
        header_after(
            &[
                ("http://example.com/", &["id=1", "theme=dark"], 0),
                ("http://example.com/", &["id=gone; Max-Age=0"], 5),
            ],
            "http://example.com/",
            6
        ),
        "[theme=dark]"
    );
}

#[test]
fn secure_cookie_is_sent_over_https_only() {
    let answers: &[(&str, &[&str], i64)] = &[("https://example.com/", &["id=1; Secure"], 0)];

    assert_eq!(
        (
            header_after(answers, "https://example.com/", 1),
            header_after(answers, "http://example.com/", 1)
        ),
        ("[id=1]".into(), "[]".into())
    );
}

#[test]
fn longer_paths_come_first_then_older_cookies() {
    assert_eq!(
        header_after(
            &[
                ("http://example.com/", &["b=1; Path=/", "a=2; Path=/"], 0),
                ("http://example.com/", &["c=3; Path=/shop"], 1),
            ],
            "http://example.com/shop/cart",
            2
        ),
        "[c=3; b=1; a=2]"
    );
}

#[test]
fn a_cookie_set_again_takes_the_new_value() {
    assert_eq!(
        header_after(
            &[
                ("http://example.com:8080/", &["id=1"], 0),
                ("http://example.com/", &["id=2"], 1),
            ],
            "http://example.com:9090/",
            2
        ),
        "[id=2]"
    );
}

#[test]
fn ip_host_shares_no_cookie_with_other_addresses() {
    assert_eq!(
        header_after(
            &[("http://10.0.0.1/", &["id=1; Domain=0.0.1"], 0)],
            "http://10.0.0.1/",
            1
        ),
        "[]"
    );
}
