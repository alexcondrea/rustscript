use shop_leaf::{Stock, Error}
use shop_leaf/labels::{Label, Printer}
use desk

pub fn sell(sku: String, count: Int) -> Result<String, Error> !Stock, !Printer {
    let left = Stock.take(sku, count)?
    let label: Label = labels::label(sku)
    let printed = Printer.print(label)
    Ok("${label.text} left ${left} printed ${printed} gross ${shop_leaf::gross(100)}")
}

pub fn sell_nothing() -> Result<String, Error> !Stock, !Printer {
    let count = 1 - 1
    sell("pen", count)
}

pub fn main() -> Result<(), Error> !Stock, !Printer {
    let first = sell("pen", 4)?
    let second = match sell("pen", 9) {
        Ok(sold) => sold,
        Err(error) => error.message,
    }
    println("${first}; ${second}; ${desk::remaining("pen")}")
    Ok(())
}

test "the capabilities of two modules of a leaf are replaced one by one" {
    var printed: List<String> = []
    let sold = mock Stock {
        take(_sku, count) => Ok(10 - count)
    }, Printer {
        print(label) => {
            printed = printed + [label.text]
            7
        }
    } in {
        sell("ink", 3)
    }
    assert_eq(sold, Ok("[ink] left 7 printed 7 gross 119"))
    assert_eq(printed, ["[ink]"])
}
