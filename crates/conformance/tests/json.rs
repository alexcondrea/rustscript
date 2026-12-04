//! JSON keys are the field names as written, so a camelCase API needs no
//! renaming feature: name the field `isActive`.

use rsc_conformance::run_source;

const CAMEL_CASE: &str = r#"
use std/json::{Json}
use std/sql::{Sql, Error}
use std/list

pub struct Degree {
    pub id: Int,
    pub isActive: Bool,
}

fn load() -> Result<List<Degree>, Error> !Sql {
    let _ = Sql.execute("CREATE TABLE degree (id INTEGER, is_active INTEGER)")?
    let _ = Sql.execute("INSERT INTO degree VALUES (1, 1)")?
    Sql.query<Degree>("SELECT id, is_active AS isActive FROM degree")
}

pub fn main() -> Result<(), Error> !Sql {
    let encoded = json::encode(load()?)
    let decoded = match json::decode<List<Degree>>(encoded) {
        Ok(rows) => {
            let flags = for row in rows {
                "${row.isActive}"
            }
            flags.join(",")
        }
        Err(message) => message,
    }
    println("${encoded} ${decoded}")
    Ok(())
}
"#;

#[test]
fn camel_case_field_survives_sql_json_encode_and_decode() {
    assert_eq!(
        run_source(CAMEL_CASE),
        Ok(r#"[{"id":1,"isActive":true}] true"#.into())
    );
}
