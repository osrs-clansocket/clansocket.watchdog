use crate::grammars::argument::read;
use crate::types::argument::{Command, Flag, Group, Kind, Limit, Values};
use crate::types::fault::Fault;

const fn flag(name: &'static str, kind: Kind<'static>, required: bool) -> Flag<'static> {
    Flag {
        name,
        kind,
        required,
    }
}

const SEND: Command = Command {
    operands: &["channel"],
    flags: &[
        flag("apply", Kind::Switch, false),
        flag("dry", Kind::Switch, false),
        flag("content", Kind::Text, false),
        flag("embed", Kind::Text, false),
        flag("limit", Kind::Number { from: -5, to: 100 }, false),
        flag("severity", Kind::Choice(&["error", "warning"]), false),
        flag(
            "colour",
            Kind::Form {
                admits: |word| word.len() == 6,
                says: "six digits",
            },
            false,
        ),
    ],
    groups: &[
        Group {
            flags: &["content", "embed"],
            limit: Limit::Least,
        },
        Group {
            flags: &["apply", "dry"],
            limit: Limit::Most,
        },
    ],
};

const NEEDED: Command = Command {
    operands: &[],
    flags: &[flag("id", Kind::Text, true)],
    groups: &[],
};

fn given(words: &[&str]) -> Result<Values<'static>, Vec<Fault>> {
    let words: Vec<String> = words.iter().map(ToString::to_string).collect();
    read(&SEND, &words)
}

fn refused(words: &[&str]) -> Vec<String> {
    let faults = given(words).err().unwrap_or_default();
    faults.iter().map(ToString::to_string).collect()
}

#[test]
fn each_kind_of_value_is_read_and_an_absent_flag_holds_none() {
    let read = given(&[
        "general",
        "--content",
        "two words",
        "--limit",
        "-5",
        "--apply",
        "--severity=error",
        "--colour",
        "ffffff",
    ])
    .unwrap_or_else(|faults| panic!("{faults:?}"));
    assert_eq!(read.text("channel"), Some("general"));
    assert_eq!(read.text("content"), Some("two words"));
    assert_eq!(read.number("limit"), Some(-5));
    assert_eq!(read.text("severity"), Some("error"));
    assert_eq!(read.text("colour"), Some("ffffff"));
    assert_eq!((read.is_on("apply"), read.is_on("dry")), (true, false));
    assert_eq!(read.text("embed"), None);
}

#[test]
fn a_value_that_opens_with_dashes_is_joined_and_a_switch_takes_its_word() {
    let read = given(&["general", "--content=--not a flag", "--apply", "false"])
        .unwrap_or_else(|faults| panic!("{faults:?}"));
    assert_eq!(read.text("content"), Some("--not a flag"));
    assert_eq!(read.switch("apply"), Some(false));
    assert_eq!(read.switch("dry"), None);
    assert!(!read.is_on("apply"));
    assert_eq!(
        refused(&["general", "--content", "--apply"]),
        ["--content: no value, and it takes a text that is not empty"]
    );
}

#[test]
fn a_misspelt_flag_and_a_stray_word_are_named_and_a_flag_s_word_is_never_shown() {
    let held = ["general", "--content", "a"];
    let with = |more: &[&str]| refused(&[&held[..], more].concat());
    assert_eq!(with(&["--aply"]), ["--aply: no flag of this command"]);
    assert_eq!(with(&["-a"]), ["-a: no flag of this command"]);
    assert_eq!(with(&["more"]), ["more: no word of this command"]);
    assert_eq!(with(&["--apply", "no"]), ["no: no word of this command"]);
    for words in [&["--token", "hidden"][..], &["--token=hidden"]] {
        assert_eq!(with(words), ["--token: no flag of this command"]);
    }
}

#[test]
fn a_value_outside_what_a_flag_takes_is_refused_with_what_it_takes() {
    let held = ["general", "--content", "a"];
    let with = |more: &[&str]| refused(&[&held[..], more].concat());
    let number = "and it takes a whole number from -5 to 100";
    for word in ["", "500", "-6", "1.5", "ten"] {
        let expected = format!("--limit: found \"{word}\", {number}");
        assert_eq!(with(&["--limit", word]), [expected]);
    }
    assert_eq!(
        with(&["--severity", "warnin"]),
        ["--severity: found \"warnin\", and it takes one of error, warning"]
    );
    assert_eq!(
        with(&["--colour", "fff"]),
        ["--colour: found \"fff\", and it takes six digits"]
    );
    assert_eq!(
        with(&["--apply=no"]),
        ["--apply: found \"no\", and it takes no value, true or false"]
    );
    assert_eq!(with(&["--content", "b"]), ["--content: given twice"]);
}

#[test]
fn every_fault_of_a_call_is_shown_at_once() {
    assert_eq!(
        refused(&["--apply", "--dry", "--limit", "x"]),
        [
            "--limit: found \"x\", and it takes a whole number from -5 to 100",
            "<channel>: required and missing",
            "one of --content, --embed is required",
            "only one of --apply, --dry is allowed",
        ]
    );
    assert_eq!(
        read(&NEEDED, &[]),
        Err(vec![Fault::Missing("id".to_string())])
    );
}
