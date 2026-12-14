// expect: {"id":1,"amount":"19.90","status":{"type":"Paid"}} Invoice { id: 2, amount: 5.00, status: Status::Refused { reason: "late" } } true
use std/json::{Json, Error}
use billing::{Invoice, Status}

pub fn main() -> Result<(), Error> {
    let invoice = Invoice { id: 1, amount: 19.90d, status: Status::Paid }
    let encoded = json::encode(invoice)
    let decoded = json::decode<Invoice>("{\"id\":2,\"amount\":\"5.00\",\"status\":{\"type\":\"Refused\",\"reason\":\"late\"}}")?
    let again = json::decode<Invoice>(encoded)?
    println("${encoded} ${decoded} ${again == invoice}")
    Ok(())
}
