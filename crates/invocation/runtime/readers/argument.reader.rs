use crate::types::fault::Fault;

pub fn passed() -> Result<Vec<String>, Fault> {
    std::env::args_os()
        .enumerate()
        .skip(1)
        .map(|(place, word)| {
            word.into_string()
                .map_err(|_| Fault::Encoded(format!("argument {place}")))
        })
        .collect()
}
