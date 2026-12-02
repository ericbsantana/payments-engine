use csv::StringRecord;
use rust_decimal::Decimal;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amount(Decimal);

impl Amount {
    pub fn new(value: Decimal) -> Option<Self> {
        let value = value.normalize();
        (value >= Decimal::ZERO && value.scale() <= 4).then_some(Self(value))
    }

    pub fn value(self) -> Decimal {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Op {
    Deposit(Amount),
    Withdrawal(Amount),
    Dispute,
    Resolve,
    Chargeback,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub client: u16,
    pub tx: u32,
    pub op: Op,
}

pub fn is_header(record: &StringRecord) -> bool {
    record
        .get(0)
        .is_some_and(|f| f.eq_ignore_ascii_case("type"))
}

fn parse_amount(text: &str) -> Option<Amount> {
    let unsigned = text.strip_prefix(['+', '-']).unwrap_or(text);
    if !unsigned.chars().all(|c| c.is_ascii_digit() || c == '.') {
        return None;
    }
    Decimal::from_str_exact(text).ok().and_then(Amount::new)
}

pub fn parse(record: &StringRecord) -> Result<Row, String> {
    let field = |i: usize| record.get(i).unwrap_or("");
    let client = field(1)
        .parse()
        .map_err(|_| format!("invalid client {:?}", field(1)))?;
    let tx = field(2)
        .parse()
        .map_err(|_| format!("invalid tx {:?}", field(2)))?;
    let amount = || parse_amount(field(3)).ok_or_else(|| format!("invalid amount {:?}", field(3)));
    let op = match field(0).to_ascii_lowercase().as_str() {
        "deposit" => Op::Deposit(amount()?),
        "withdrawal" => Op::Withdrawal(amount()?),
        "dispute" => Op::Dispute,
        "resolve" => Op::Resolve,
        "chargeback" => Op::Chargeback,
        other => return Err(format!("unknown type {other:?}")),
    };
    Ok(Row { client, tx, op })
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    fn parse_line(fields: &[&str]) -> Result<Row, String> {
        parse(&StringRecord::from(fields.to_vec()))
    }

    fn amount(value: Decimal) -> Amount {
        Amount::new(value).unwrap()
    }

    #[test]
    fn parses_deposit() {
        let row = parse_line(&["deposit", "1", "2", "1.5"]).unwrap();
        assert_eq!(
            row,
            Row {
                client: 1,
                tx: 2,
                op: Op::Deposit(amount(dec!(1.5)))
            }
        );
    }

    #[test]
    fn type_is_case_insensitive() {
        let row = parse_line(&["WithDrawal", "1", "2", "1"]).unwrap();
        assert_eq!(row.op, Op::Withdrawal(amount(dec!(1))));
    }

    #[test]
    fn rejects_unknown_type() {
        assert!(parse_line(&["transfer", "1", "2", "1"]).is_err());
    }

    #[test]
    fn rejects_out_of_range_client() {
        assert!(parse_line(&["deposit", "70000", "2", "1"]).is_err());
    }

    #[test]
    fn rejects_negative_tx() {
        assert!(parse_line(&["deposit", "1", "-2", "1"]).is_err());
    }

    #[test]
    fn rejects_negative_withdrawal() {
        assert!(parse_line(&["withdrawal", "1", "2", "-5"]).is_err());
    }

    #[test]
    fn rejects_negative_deposit() {
        assert!(parse_line(&["deposit", "1", "2", "-0.0001"]).is_err());
    }

    #[test]
    fn rejects_unparseable_amount() {
        assert!(parse_line(&["deposit", "1", "2", "abc"]).is_err());
    }

    #[test]
    fn rejects_deposit_without_amount() {
        assert!(parse_line(&["deposit", "1", "2"]).is_err());
        assert!(parse_line(&["deposit", "1", "2", ""]).is_err());
    }

    #[test]
    fn rejects_more_than_four_significant_decimals() {
        assert!(parse_line(&["deposit", "1", "2", "1.00001"]).is_err());
    }

    #[test]
    fn accepts_trailing_zeros_beyond_four_decimals() {
        let row = parse_line(&["deposit", "1", "2", "1.50000"]).unwrap();
        assert_eq!(row.op, Op::Deposit(amount(dec!(1.5))));
    }

    #[test]
    fn rejects_scientific_notation() {
        assert!(parse_line(&["deposit", "1", "2", "1e2"]).is_err());
    }

    #[test]
    fn rejects_digit_separators() {
        assert!(parse_line(&["deposit", "1", "2", "1_000"]).is_err());
    }

    #[test]
    fn rejects_precision_beyond_decimal_instead_of_rounding() {
        assert!(parse_line(&["deposit", "1", "2", "1.000000000000000000000000000049"]).is_err());
        assert!(parse_line(&["deposit", "1", "2", "0.00000000000000000000000000001"]).is_err());
    }

    #[test]
    fn rejects_two_decimal_points() {
        assert!(parse_line(&["deposit", "1", "2", "1.2.3"]).is_err());
    }

    #[test]
    fn rejects_amount_without_digits() {
        assert!(parse_line(&["deposit", "1", "2", "."]).is_err());
        assert!(parse_line(&["deposit", "1", "2", "-"]).is_err());
    }

    #[test]
    fn accepts_leading_or_trailing_point() {
        assert_eq!(
            parse_line(&["deposit", "1", "2", ".5"]).unwrap().op,
            Op::Deposit(amount(dec!(0.5)))
        );
        assert_eq!(
            parse_line(&["deposit", "1", "2", "5."]).unwrap().op,
            Op::Deposit(amount(dec!(5)))
        );
    }

    #[test]
    fn accepts_zero_amount() {
        let row = parse_line(&["withdrawal", "1", "2", "0"]).unwrap();
        assert_eq!(row.op, Op::Withdrawal(amount(dec!(0))));
    }

    #[test]
    fn negative_zero_is_zero() {
        let row = parse_line(&["deposit", "1", "2", "-0.0"]).unwrap();
        let Op::Deposit(a) = row.op else {
            panic!("expected deposit")
        };
        assert_eq!(a.value().to_string(), "0");
    }

    #[test]
    fn dispute_ignores_amount_even_if_malformed() {
        let row = parse_line(&["dispute", "1", "2", "garbage"]).unwrap();
        assert_eq!(
            row,
            Row {
                client: 1,
                tx: 2,
                op: Op::Dispute
            }
        );
    }

    #[test]
    fn dispute_without_amount_column() {
        let row = parse_line(&["Resolve", "1", "2"]).unwrap();
        assert_eq!(row.op, Op::Resolve);
    }

    #[test]
    fn detects_header_case_insensitively() {
        assert!(is_header(&StringRecord::from(vec![
            "Type", "client", "tx", "amount"
        ])));
        assert!(!is_header(&StringRecord::from(vec![
            "deposit", "1", "1", "1"
        ])));
    }
}
