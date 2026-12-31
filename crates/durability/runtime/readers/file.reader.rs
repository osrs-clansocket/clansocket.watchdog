use std::io;

pub fn present<T>(read: io::Result<T>) -> io::Result<Option<T>> {
    match read {
        Ok(value) => Ok(Some(value)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
mod tests {
    use std::io;

    use super::present;

    fn failed(kind: io::ErrorKind) -> io::Result<u8> {
        Err(io::Error::from(kind))
    }

    #[test]
    fn not_found_is_absent_and_every_other_error_stays_an_error() {
        assert_eq!(present(Ok(1)).ok(), Some(Some(1)));
        assert_eq!(present(failed(io::ErrorKind::NotFound)).ok(), Some(None));
        assert!(present(failed(io::ErrorKind::PermissionDenied)).is_err());
    }
}
