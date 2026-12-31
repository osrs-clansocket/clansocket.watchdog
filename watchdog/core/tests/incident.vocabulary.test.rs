use super::Cause;

const VOCABULARY: &str = "../relay/core/declarations/vocabulary.declaration.json";

#[derive(serde::Deserialize)]
#[serde(rename_all = "lowercase")]
enum Planted {
    Fourth,
    Restart,
    Slow,
    Unreachable,
}

#[test]
fn a_fourth_cause_is_read_from_the_refusal() {
    let mut causes = admitted::<Cause>();
    causes.push("fourth".to_owned());
    causes.sort();
    assert_eq!(admitted::<Planted>(), causes);
    let named = [
        Planted::Fourth,
        Planted::Restart,
        Planted::Slow,
        Planted::Unreachable,
    ];
    assert_eq!(named.len(), causes.len());
}

fn admitted<T: serde::de::DeserializeOwned>() -> Vec<String> {
    let refusal = serde_json::from_str::<T>("\"\"")
        .err()
        .map_or_default(|error| error.to_string());
    let mut causes: Vec<String> = refusal
        .split('`')
        .skip(1)
        .step_by(2)
        .filter(|word| !word.is_empty())
        .map(str::to_owned)
        .collect();
    causes.sort();
    causes
}

#[test]
fn each_cause_has_its_text_in_the_relay_s_vocabulary_and_no_other_word_stands_there()
-> Result<(), Box<dyn std::error::Error>> {
    let place = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(VOCABULARY);
    let declared: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(place)?)?;
    let mut words: Vec<String> = declared["lists"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|list| list["program"] == "watchdog")
        .filter_map(|list| list["words"].as_array())
        .flatten()
        .filter_map(|entry| entry["word"].as_str().map(str::to_owned))
        .collect();
    words.sort();
    assert!(
        !words.is_empty(),
        "the vocabulary holds no word of the watchdog"
    );
    assert_eq!(admitted::<Cause>(), words);
    Ok(())
}
