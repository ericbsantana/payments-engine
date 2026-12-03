mod engine;
mod input;

use std::collections::BTreeMap;
use std::error::Error;
use std::process::ExitCode;
use std::{env, io};

use engine::{Account, Engine};

fn write_accounts<W: io::Write>(
    accounts: &BTreeMap<u16, Account>,
    out: W,
) -> Result<(), Box<dyn Error>> {
    let records = accounts
        .iter()
        .map(|(client, a)| {
            let total = a.total().ok_or("total balance overflow")?;
            Ok([
                client.to_string(),
                a.available.normalize().to_string(),
                a.held.normalize().to_string(),
                total.normalize().to_string(),
                a.locked.to_string(),
            ])
        })
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;

    let mut wtr = csv::Writer::from_writer(out);
    wtr.write_record(["client", "available", "held", "total", "locked"])?;
    for record in records {
        wtr.write_record(record)?;
    }
    wtr.flush()?;
    Ok(())
}

fn run() -> Result<(), Box<dyn Error>> {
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
            Err(e) if e.is_io_error() => return Err(e.into()),
            Ok(record) if i == 0 && input::is_header(&record) => continue,
            Ok(record) => input::parse(&record),
            Err(e) => Err(e.to_string()),
        };
        match row {
            Ok(row) => engine.apply(row)?,
            Err(e) => eprintln!("skipping record {}: {e}", i + 1),
        }
    }
    write_accounts(engine.accounts(), io::stdout().lock())
}

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}
