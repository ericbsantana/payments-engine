use std::fs;
use std::process::{Command, Output};

fn sample(name: &str) -> String {
    format!("{}/samples/{name}", env!("CARGO_MANIFEST_DIR"))
}

fn run(args: &[String]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_transactions"))
        .args(args)
        .output()
        .unwrap()
}

fn assert_sample(name: &str) {
    let output = run(&[sample(&format!("{name}.csv"))]);
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected = fs::read_to_string(sample(&format!("{name}.expected.csv"))).unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), expected);
}

#[test]
fn spec_example() {
    assert_sample("spec_example");
}

#[test]
fn dispute_then_resolve() {
    assert_sample("dispute_resolve");
}

#[test]
fn chargeback_locks_account() {
    assert_sample("chargeback");
}

#[test]
fn messy_input_without_header() {
    assert_sample("messy_no_header");
}

#[test]
fn header_is_consumed_silently() {
    let output = run(&[sample("spec_example.csv")]);
    assert!(
        output.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn reference_rows_without_amount_column() {
    assert_sample("no_amount_column");
}

#[test]
fn invalid_dispute_transitions_are_ignored() {
    assert_sample("dispute_edge_cases");
}

#[test]
fn only_deposits_and_withdrawals_create_accounts() {
    assert_sample("account_creation");
}

#[test]
fn locked_account_settles_open_disputes_and_refuses_new_ones() {
    assert_sample("locked_account");
}

#[test]
fn four_decimal_amounts_stay_exact() {
    assert_sample("precision");
}

#[test]
fn header_only_input_prints_header_only() {
    assert_sample("header_only");
}

#[test]
fn crlf_line_endings() {
    assert_sample("crlf");
}

#[test]
fn overflow_fails_without_output() {
    let output = run(&[sample("overflow.csv")]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("overflow"));
}

#[test]
fn unreadable_input_fails_without_output() {
    let output = run(&[sample("")]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
}

#[test]
fn missing_argument_fails() {
    let output = run(&[]);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
}
