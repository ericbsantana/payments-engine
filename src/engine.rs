use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;

use rust_decimal::{Decimal, dec};

use crate::input::{Amount, Op, Row};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
        exact_add(self.available, self.held)
    }
}

// Decimal::MAX / 10^4: the largest magnitude Decimal holds exactly at four decimal places.
const MAX_BALANCE: Decimal = dec!(7922816251426433759354395.0335);

fn exact_add(a: Decimal, b: Decimal) -> Option<Decimal> {
    a.checked_add(b).filter(|sum| sum.abs() <= MAX_BALANCE)
}

fn exact_sub(a: Decimal, b: Decimal) -> Option<Decimal> {
    a.checked_sub(b).filter(|diff| diff.abs() <= MAX_BALANCE)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DepositState {
    Processed,
    Disputed,
    Resolved,
    ChargedBack,
}

struct Deposit {
    client: u16,
    amount: Decimal,
    state: DepositState,
}

#[derive(Default)]
pub struct Engine {
    accounts: BTreeMap<u16, Account>,
    seen: HashSet<u32>,
    deposits: HashMap<u32, Deposit>,
}

impl Engine {
    pub fn accounts(&self) -> &BTreeMap<u16, Account> {
        &self.accounts
    }

    pub fn apply(&mut self, row: Row) -> Result<(), Overflow> {
        match row.op {
            Op::Deposit(amount) => self.deposit(row.client, row.tx, amount),
            Op::Withdrawal(amount) => self.withdraw(row.client, row.tx, amount),
            Op::Dispute | Op::Resolve | Op::Chargeback => {
                self.transition(row.client, row.tx, row.op)
            }
        }
    }

    fn deposit(&mut self, client: u16, tx: u32, amount: Amount) -> Result<(), Overflow> {
        if !self.seen.insert(tx) {
            return Ok(());
        }
        let account = self.accounts.entry(client).or_default();
        account.available = exact_add(account.available, amount.value()).ok_or(Overflow { tx })?;
        self.deposits.insert(
            tx,
            Deposit {
                client,
                amount: amount.value(),
                state: DepositState::Processed,
            },
        );
        Ok(())
    }

    fn withdraw(&mut self, client: u16, tx: u32, amount: Amount) -> Result<(), Overflow> {
        if !self.seen.insert(tx) {
            return Ok(());
        }
        let account = self.accounts.entry(client).or_default();
        if !account.locked && account.available >= amount.value() {
            account.available =
                exact_sub(account.available, amount.value()).ok_or(Overflow { tx })?;
        }
        Ok(())
    }

    fn transition(&mut self, client: u16, tx: u32, op: Op) -> Result<(), Overflow> {
        let Some(deposit) = self.deposits.get_mut(&tx) else {
            return Ok(());
        };
        if deposit.client != client {
            return Ok(());
        }
        let Some(account) = self.accounts.get_mut(&client) else {
            return Ok(());
        };
        let amount = deposit.amount;
        let overflow = Overflow { tx };
        deposit.state = match (op, deposit.state) {
            (Op::Dispute, DepositState::Processed) if !account.locked => {
                account.available = exact_sub(account.available, amount).ok_or(overflow)?;
                account.held = exact_add(account.held, amount).ok_or(overflow)?;
                DepositState::Disputed
            }
            (Op::Resolve, DepositState::Disputed) => {
                account.held = exact_sub(account.held, amount).ok_or(overflow)?;
                account.available = exact_add(account.available, amount).ok_or(overflow)?;
                DepositState::Resolved
            }
            (Op::Chargeback, DepositState::Disputed) => {
                account.held = exact_sub(account.held, amount).ok_or(overflow)?;
                account.locked = true;
                DepositState::ChargedBack
            }
            _ => return Ok(()),
        };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    fn reference(client: u16, tx: u32, op: Op) -> Row {
        Row { client, tx, op }
    }

    fn account(e: &Engine, client: u16) -> (Decimal, Decimal, bool) {
        let a = &e.accounts()[&client];
        (a.available, a.held, a.locked)
    }

    fn funded(value: Decimal) -> Engine {
        let mut e = Engine::default();
        e.apply(deposit(1, 1, value)).unwrap();
        e
    }

    #[test]
    fn deposit_that_would_round_is_an_overflow() {
        let mut e = funded(MAX_BALANCE);
        assert_eq!(
            e.apply(deposit(1, 2, dec!(0.0001))),
            Err(Overflow { tx: 2 })
        );
        assert_eq!(available(&e, 1), MAX_BALANCE);
    }

    #[test]
    fn deposit_onto_zero_balance_with_fewer_decimals() {
        let mut e = funded(dec!(125.5651));
        e.apply(withdrawal(1, 2, dec!(125.5651))).unwrap();
        e.apply(deposit(1, 3, dec!(910.59))).unwrap();
        assert_eq!(available(&e, 1), dec!(910.59));
    }

    #[test]
    fn dispute_that_would_round_held_is_an_overflow() {
        let mut e = funded(MAX_BALANCE);
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(deposit(1, 3, dec!(0.0001))).unwrap();
        assert_eq!(
            e.apply(reference(1, 3, Op::Dispute)),
            Err(Overflow { tx: 3 })
        );
    }

    #[test]
    fn total_that_would_round_is_none() {
        let a = Account {
            available: MAX_BALANCE,
            held: dec!(0.0001),
            locked: false,
        };
        assert_eq!(a.total(), None);
    }

    #[test]
    fn dispute_from_other_client_leaves_both_accounts_unchanged() {
        let mut e = funded(dec!(10));
        e.apply(deposit(2, 2, dec!(1))).unwrap();
        e.apply(reference(2, 1, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(10), dec!(0), false));
        assert_eq!(account(&e, 2), (dec!(1), dec!(0), false));
    }

    #[test]
    fn duplicate_deposit_keeps_original_amount_for_disputes() {
        let mut e = funded(dec!(1));
        e.apply(deposit(1, 1, dec!(5))).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(0), dec!(1), false));
    }

    #[test]
    fn dispute_moves_funds_to_held() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(0), dec!(10), false));
    }

    #[test]
    fn resolve_releases_held_funds() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Resolve)).unwrap();
        assert_eq!(account(&e, 1), (dec!(10), dec!(0), false));
    }

    #[test]
    fn dispute_of_unknown_tx_is_ignored() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 99, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(10), dec!(0), false));
    }

    #[test]
    fn dispute_of_withdrawal_is_ignored() {
        let mut e = funded(dec!(10));
        e.apply(withdrawal(1, 2, dec!(4))).unwrap();
        e.apply(reference(1, 2, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(6), dec!(0), false));
    }

    #[test]
    fn dispute_from_other_client_is_ignored_and_creates_no_account() {
        let mut e = funded(dec!(10));
        e.apply(reference(2, 1, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(10), dec!(0), false));
        assert!(!e.accounts().contains_key(&2));
    }

    #[test]
    fn second_dispute_is_ignored() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(0), dec!(10), false));
    }

    #[test]
    fn resolve_without_dispute_is_ignored() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 1, Op::Resolve)).unwrap();
        assert_eq!(account(&e, 1), (dec!(10), dec!(0), false));
    }

    #[test]
    fn dispute_after_resolve_is_ignored() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Resolve)).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(10), dec!(0), false));
    }

    #[test]
    fn dispute_of_spent_deposit_makes_available_negative() {
        let mut e = funded(dec!(10));
        e.apply(withdrawal(1, 2, dec!(10))).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(-10), dec!(10), false));
        assert_eq!(e.accounts()[&1].total(), Some(dec!(0)));
    }

    #[test]
    fn negative_available_blocks_withdrawals() {
        let mut e = funded(dec!(10));
        e.apply(withdrawal(1, 2, dec!(10))).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(withdrawal(1, 3, dec!(0))).unwrap();
        assert_eq!(available(&e, 1), dec!(-10));
    }

    #[test]
    fn chargeback_removes_held_funds_and_locks() {
        let mut e = funded(dec!(10));
        e.apply(deposit(1, 2, dec!(5))).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Chargeback)).unwrap();
        assert_eq!(account(&e, 1), (dec!(5), dec!(0), true));
    }

    #[test]
    fn chargeback_without_dispute_is_ignored() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 1, Op::Chargeback)).unwrap();
        assert_eq!(account(&e, 1), (dec!(10), dec!(0), false));
    }

    #[test]
    fn chargeback_after_resolve_is_ignored() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Resolve)).unwrap();
        e.apply(reference(1, 1, Op::Chargeback)).unwrap();
        assert_eq!(account(&e, 1), (dec!(10), dec!(0), false));
    }

    #[test]
    fn locked_account_refuses_new_disputes() {
        let mut e = funded(dec!(10));
        e.apply(deposit(1, 2, dec!(5))).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Chargeback)).unwrap();
        e.apply(reference(1, 2, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(5), dec!(0), true));
    }

    #[test]
    fn deposit_after_lock_cannot_be_disputed() {
        let mut e = funded(dec!(10));
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Chargeback)).unwrap();
        e.apply(deposit(1, 2, dec!(3))).unwrap();
        e.apply(reference(1, 2, Op::Dispute)).unwrap();
        assert_eq!(account(&e, 1), (dec!(3), dec!(0), true));
    }

    #[test]
    fn open_dispute_can_still_resolve_after_lock() {
        let mut e = funded(dec!(10));
        e.apply(deposit(1, 2, dec!(5))).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 2, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Chargeback)).unwrap();
        e.apply(reference(1, 2, Op::Resolve)).unwrap();
        assert_eq!(account(&e, 1), (dec!(5), dec!(0), true));
    }

    #[test]
    fn open_dispute_can_still_charge_back_after_lock() {
        let mut e = funded(dec!(10));
        e.apply(deposit(1, 2, dec!(5))).unwrap();
        e.apply(reference(1, 1, Op::Dispute)).unwrap();
        e.apply(reference(1, 2, Op::Dispute)).unwrap();
        e.apply(reference(1, 1, Op::Chargeback)).unwrap();
        e.apply(reference(1, 2, Op::Chargeback)).unwrap();
        assert_eq!(account(&e, 1), (dec!(0), dec!(0), true));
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
    fn deposit_above_max_balance_is_an_overflow() {
        let mut e = Engine::default();
        assert_eq!(
            e.apply(deposit(1, 1, Decimal::MAX)),
            Err(Overflow { tx: 1 })
        );
    }
}
