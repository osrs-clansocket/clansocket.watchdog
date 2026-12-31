use std::io;

use durability::present_ms;

pub fn now_ms() -> io::Result<i64> {
    i64::try_from(present_ms()?).map_err(io::Error::other)
}
