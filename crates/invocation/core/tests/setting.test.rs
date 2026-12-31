use std::ffi::OsString;
use std::io;
use std::os::unix::ffi::OsStringExt;

use crate::grammars::setting::{lines, read};
use crate::types::fault::Fault;
use crate::types::setting::{Secret, Setting, Settings};

const PLACE: &str = "PLACE";
const NOTE: &str = "NOTE";
const TOKEN: &str = "TOKEN";
const WORD: &str = "not-to-be-seen";

const fn row(name: &'static str, required: bool, secret: bool) -> Setting {
    Setting {
        name,
        required,
        secret,
    }
}

const ROWS: [Setting; 3] = [
    row(PLACE, true, false),
    row(NOTE, false, false),
    row(TOKEN, true, true),
];

fn given(held: &[(&str, &str)], file: Option<&str>) -> Result<Settings, Vec<Fault>> {
    let look = |name: &str| {
        let found = held.iter().find(|(known, _)| *known == name);
        found.map(|(_, value)| OsString::from(value))
    };
    let open = |_: &str| {
        file.map(str::to_string)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))
    };
    read(&ROWS, look, open)
}

fn refused(held: &[(&str, &str)], file: Option<&str>) -> Vec<String> {
    let faults = given(held, file).err().unwrap_or_default();
    faults.iter().map(ToString::to_string).collect()
}

#[test]
fn a_secret_comes_from_its_variable_or_its_file_and_an_optional_setting_may_lack() {
    let direct = given(&[(PLACE, "here"), (TOKEN, WORD)], None);
    let direct = direct.unwrap_or_else(|faults| panic!("{faults:?}"));
    let filed = given(
        &[(PLACE, "here"), ("TOKEN_FILE", "t")],
        Some(&format!("{WORD}\r\n")),
    );
    assert_eq!(filed.as_ref(), Ok(&direct));
    assert_eq!(direct.text(PLACE), Ok("here"));
    assert_eq!(direct.text(NOTE), Err(Fault::Unset(NOTE.to_string())));
    let token = direct.secret(TOKEN).map(Secret::exposed);
    assert_eq!(token, Ok(WORD));
}

#[test]
fn every_missing_name_is_shown_at_once_and_an_empty_one_counts_as_missing() {
    let missing = ["PLACE: required and not set", "TOKEN: required and not set"];
    assert_eq!(refused(&[], None), missing);
    assert_eq!(refused(&[(PLACE, ""), (TOKEN, "")], None), missing);
    assert_eq!(refused(&[("TOKEN_FILE", "t")], Some("\n")), missing);
}

#[test]
fn no_output_shows_a_secret_or_the_path_it_was_looked_for_at() {
    let held = given(&[(PLACE, "here"), (TOKEN, WORD)], None);
    let shown = format!("{held:?}");
    assert!(shown.contains("a hidden value"), "{shown}");
    assert!(!shown.contains(WORD), "{shown}");
    let place = (PLACE, "here");
    assert_eq!(
        refused(&[place, ("TOKEN_FILE", WORD)], None),
        ["TOKEN_FILE: the file it names is not readable: entity not found"]
    );
    assert_eq!(
        refused(&[place, (TOKEN, WORD), ("TOKEN_FILE", WORD)], None),
        ["TOKEN and TOKEN_FILE: only one may be set"]
    );
}

#[test]
fn a_file_of_settings_is_read_line_by_line() {
    let text = "# a note\n\nPLACE=here # and why\nexport NOTE = \"two # words\" # end\nTOKEN='a=b'\nLAST=\nHASH=a#b\n";
    let held = lines(text).unwrap_or_else(|line| panic!("{line}"));
    let word = |name: &str| held.get(name).map(String::as_str);
    assert_eq!(word(PLACE), Some("here"));
    assert_eq!(word(NOTE), Some("two # words"));
    assert_eq!(word(TOKEN), Some("a=b"));
    assert_eq!((word("LAST"), word("HASH")), (Some(""), Some("a#b")));
    for (broken, line) in [("PLACE", 1), ("A=1\nB=\"open\n", 2), ("A='x' y", 1)] {
        assert_eq!(lines(broken), Err(line), "{broken}");
    }
}

#[test]
fn a_value_that_is_no_text_is_refused_by_its_name() {
    let look = |name: &str| (name == PLACE).then(|| OsString::from_vec(vec![0xff]));
    let open = |_: &str| Ok(String::new());
    let rows = [row(PLACE, true, false)];
    assert_eq!(
        read(&rows, look, open),
        Err(vec![Fault::Encoded(PLACE.to_string())])
    );
}
