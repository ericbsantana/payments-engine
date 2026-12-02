use std::collections::{BTreeMap, HashSet};
use std::fmt;

use rust_decimal::Decimal;

use crate::input::{Amount, Op, Row};

#[derive(Debug, PartialEq, Eq)]
pub struct Overflow {
    pub tx: u32,
}

impl fmt::Display for Overflow {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "balance overflow at tx {}", self.tx)
    }
}

impl std::error::Error for Overflow {}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Account {
    pub available: Decimal,
    pub held: Decimal,
    pub locked: bool,
}

impl Account {
    pub fn total(&self) -> Option<Decimal> {
        self.available.checked_add(self.held)
    }
}

#[derive(Default)]
pub struct Engine {
    accounts: BTreeMap<u16, Account>,
    seen: HashSet<u32>,
}

impl Engine {
    pub fn accounts(&self) -> &BTreeMap<u16, Account> {
        &self.accounts
    }

    pub fn apply(&mut self, row: Row) -> Result<(), Overflow> {
        match row.op {
            Op::Deposit(amount) => self.deposit(row.client, row.tx, amount),
            Op::Withdrawal(amount) => self.withdraw(row.client, row.tx, amount),
            Op::Dispute | Op::Resolve | Op::Chargeback => Ok(()),
        }
    }

    fn deposit(&mut self, client: u16, tx: u32, amount: Amount) -> Result<(), Overflow> {
        if !self.seen.insert(tx) {
            return Ok(());
        }
        let account = self.accounts.entry(client).or_default();
        account.available = account
            .available
            .checked_add(amount.value())
            .ok_or(Overflow { tx })?;
        Ok(())
    }

    fn withdraw(&mut self, client: u16, tx: u32, amount: Amount) -> Result<(), Overflow> {
        if !self.seen.insert(tx) {
            return Ok(());
        }
        let account = self.accounts.entry(client).or_default();
        if !account.locked && account.available >= amount.value() {
            account.available = account
                .available
                .checked_sub(amount.value())
                .ok_or(Overflow { tx })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_decimal::dec;

    fn deposit(client: u16, tx: u32, value: Decimal) -> Row {
        Row {
            client,
            tx,
            op: Op::Deposit(Amount::new(value).unwrap()),
        }
    }

    fn withdrawal(client: u16, tx: u32, value: Decimal) -> Row {
        Row {
            client,
            tx,
            op: Op::Withdrawal(Amount::new(value).unwrap()),
        }
    }

    fn available(e: &Engine, client: u16) -> Decimal {
        e.accounts()[&client].available
    }

    #[test]
    fn deposit_credits_available() {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, dec!(1.5))).unwrap();
        e.apply(deposit(1, 2, dec!(2))).unwrap();
        assert_eq!(available(&e, 1), dec!(3.5));
    }

    #[test]
    fn withdrawal_debits_available() {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, dec!(3))).unwrap();
        e.apply(withdrawal(1, 2, dec!(1))).unwrap();
        assert_eq!(available(&e, 1), dec!(2));
    }

    #[test]
    fn withdrawal_beyond_available_is_refused() {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, dec!(1.5))).unwrap();
        e.apply(withdrawal(1, 2, dec!(2))).unwrap();
        assert_eq!(available(&e, 1), dec!(1.5));
    }

    #[test]
    fn duplicate_deposit_is_ignored() {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, dec!(1))).unwrap();
        e.apply(deposit(1, 1, dec!(5))).unwrap();
        assert_eq!(available(&e, 1), dec!(1));
    }

    #[test]
    fn failed_withdrawal_id_cannot_be_reused() {
        let mut e = Engine::default();
        e.apply(withdrawal(1, 7, dec!(999))).unwrap();
        e.apply(deposit(1, 7, dec!(5))).unwrap();
        assert_eq!(available(&e, 1), dec!(0));
    }

    #[test]
    fn duplicate_does_not_create_account() {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, dec!(1))).unwrap();
        e.apply(deposit(2, 1, dec!(1))).unwrap();
        assert!(!e.accounts().contains_key(&2));
    }

    #[test]
    fn failed_withdrawal_creates_account() {
        let mut e = Engine::default();
        e.apply(withdrawal(3, 1, dec!(1))).unwrap();
        assert_eq!(e.accounts()[&3], Account::default());
    }

    #[test]
    fn locked_account_refuses_withdrawal_but_records_id() {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, dec!(10))).unwrap();
        e.accounts.get_mut(&1).unwrap().locked = true;
        e.apply(withdrawal(1, 2, dec!(1))).unwrap();
        e.apply(deposit(1, 2, dec!(1))).unwrap();
        assert_eq!(available(&e, 1), dec!(10));
    }

    #[test]
    fn locked_account_accepts_deposit() {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, dec!(10))).unwrap();
        e.accounts.get_mut(&1).unwrap().locked = true;
        e.apply(deposit(1, 2, dec!(1))).unwrap();
        assert_eq!(available(&e, 1), dec!(11));
    }

    #[test]
    fn deposit_overflow_is_an_error() {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, Decimal::MAX)).unwrap();
        assert_eq!(e.apply(deposit(1, 2, dec!(1))), Err(Overflow { tx: 2 }));
    }
}
