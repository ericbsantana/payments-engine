use std::collections::HashMap;
use std::error::Error;
use std::{env, io};

use rust_decimal::Decimal;
use serde::Deserialize;

#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
enum TxType {
    Deposit,
    Withdrawal,
    Dispute,
    Resolve,
    Chargeback,
}

#[derive(Debug, Deserialize)]
struct Row {
    #[serde(rename = "type")]
    kind: TxType,
    client: u16,
    tx: u32,
    #[serde(with = "rust_decimal::serde::str_option")]
    amount: Option<Decimal>,
}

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
        match (row.kind, row.amount) {
            (TxType::Deposit, Some(amount)) => account.available += amount,
            (TxType::Withdrawal, Some(amount)) if account.available >= amount => {
                account.available -= amount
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
    let path = env::args().nth(1).ok_or("usage: transactions <input.csv>")?;
    let mut rdr = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_path(path)?;

    let mut engine = Engine::default();
    for row in rdr.deserialize() {
        match row {
            Ok(row) => engine.apply(row),
            Err(e) => eprintln!("skipping row: {e}"),
        }
    }
    engine.write(io::stdout().lock())
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    fn row(kind: TxType, client: u16, tx: u32, amount: Option<Decimal>) -> Row {
        Row { kind, client, tx, amount }
    }

    #[test]
    fn deposit_then_overdraw_is_rejected() {
        let mut e = Engine::default();
        e.apply(row(TxType::Deposit, 1, 1, Some(dec!(1.5))));
        e.apply(row(TxType::Withdrawal, 1, 2, Some(dec!(2.0))));
        e.apply(row(TxType::Withdrawal, 1, 3, Some(dec!(0.5))));
        assert_eq!(e.accounts[&1].available, dec!(1.0));
    }
}
