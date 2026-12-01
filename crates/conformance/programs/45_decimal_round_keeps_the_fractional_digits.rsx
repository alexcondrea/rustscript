// expect: 19.90 2.35 -2.35 2.34 2 3 1 -1 7.00 3.33 0.00 0.00 19.9900 "19.90"
use std/json::{Json}

pub fn main() -> String {
    let negative = (0d - 2.345d).round(2)
    let below_half = (0d - 0.5d).round(0)
    let tiny_negative = (0d - 0.004d).round(2)
    "${19.9d.round(2)} ${2.345d.round(2)} ${negative} ${2.344d.round(2)} ${1.5d.round(0)} ${2.5d.round(0)} ${0.5d.round(0)} ${below_half} ${7d.round(2)} ${(10d / 3d).round(2)} ${0.004d.round(2)} ${tiny_negative} ${19.99d.round(4)} ${json::encode(19.9d.round(2))}"
}
