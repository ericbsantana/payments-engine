mod input;

use std::collections::HashMap;
use std::error::Error;
use std::{env, io};

use input::{Op, Row};
use rust_decimal::Decimal;

#[derive(Debug, Default)]
struct Account {
    available: Decimal,
    held: Decimal,
    locked: bool,
}

#[derive(Default)]
struct Engine {
    accounts: HashMap<u16, Account>,
}

impl Engine {
    fn apply(&mut self, row: Row) {
        let account = self.accounts.entry(row.client).or_default();
        match row.op {
            Op::Deposit(amount) => account.available += amount.value(),
            Op::Withdrawal(amount) if account.available >= amount.value() => {
                account.available -= amount.value()
            }
            _ => {}
        }
    }

    fn write<W: io::Write>(&self, out: W) -> Result<(), Box<dyn Error>> {
        let mut wtr = csv::Writer::from_writer(out);
        wtr.write_record(["client", "available", "held", "total", "locked"])?;
        for (client, a) in &self.accounts {
            wtr.write_record([
                client.to_string(),
                a.available.to_string(),
                a.held.to_string(),
                (a.available + a.held).to_string(),
                a.locked.to_string(),
            ])?;
        }
        wtr.flush()?;
        Ok(())
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args()
        .nth(1)
        .ok_or("usage: transactions <input.csv>")?;
    let mut rdr = csv::ReaderBuilder::new()
        .has_headers(false)
        .trim(csv::Trim::All)
        .flexible(true)
        .from_path(path)?;

    let mut engine = Engine::default();
    for (i, record) in rdr.records().enumerate() {
        let row = match record {
            Ok(record) if i == 0 && input::is_header(&record) => continue,
            Ok(record) => input::parse(&record),
            Err(e) => Err(e.to_string()),
        };
        match row {
            Ok(row) => engine.apply(row),
            Err(e) => eprintln!("skipping record {}: {e}", i + 1),
        }
    }
    engine.write(io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use input::Amount;
    use rust_decimal::dec;

    fn row(client: u16, tx: u32, op: Op) -> Row {
        Row { client, tx, op }
    }

    fn amount(value: Decimal) -> Amount {
        Amount::new(value).unwrap()
    }

    #[test]
    fn deposit_then_overdraw_is_rejected() {
        let mut e = Engine::default();
        e.apply(row(1, 1, Op::Deposit(amount(dec!(1.5)))));
        e.apply(row(1, 2, Op::Withdrawal(amount(dec!(2.0)))));
        e.apply(row(1, 3, Op::Withdrawal(amount(dec!(0.5)))));
        assert_eq!(e.accounts[&1].available, dec!(1.0));
    }
}
