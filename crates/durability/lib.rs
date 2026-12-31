#[path = "core/converters/clock.converter.rs"]
pub(crate) mod placed_converters_clock;
#[path = "runtime/readers/clock.reader.rs"]
pub(crate) mod placed_readers_clock;
#[path = "runtime/readers/file.reader.rs"]
pub(crate) mod placed_readers_file;
#[path = "runtime/readers/line.reader.rs"]
pub(crate) mod placed_readers_line;
#[path = "runtime/resolvers/lock.resolver.rs"]
pub(crate) mod placed_resolvers_lock;
#[path = "core/types/fault.types.rs"]
pub(crate) mod placed_types_fault;
#[path = "runtime/writers/file.writer.rs"]
pub(crate) mod placed_writers_file;
#[path = "runtime/writers/line.writer.rs"]
pub(crate) mod placed_writers_line;
pub(crate) mod converters {
    pub(crate) use super::placed_converters_clock as clock;
}
pub(crate) mod readers {
    pub(crate) use super::placed_readers_clock as clock;
    pub(crate) use super::placed_readers_file as file;
    pub(crate) use super::placed_readers_line as line;
}
pub(crate) mod resolvers {
    pub(crate) use super::placed_resolvers_lock as lock;
}
pub(crate) mod types {
    pub(crate) use super::placed_types_fault as fault;
}
pub(crate) mod writers {
    pub(crate) use super::placed_writers_file as file;
    pub(crate) use super::placed_writers_line as line;
}
pub use crate::converters::clock::read_stamp;
pub use crate::converters::clock::stamped;
pub use crate::readers::clock::present_ms;
pub use crate::readers::file::present;
pub use crate::readers::line::Record;
pub use crate::readers::line::read as read_lines;
pub use crate::resolvers::lock::Holder;
pub use crate::resolvers::lock::holder;
pub use crate::resolvers::lock::reaches;
pub use crate::types::fault::Fault;
pub use crate::writers::file::Rights;
pub use crate::writers::file::replace;
pub use crate::writers::file::sweep;
pub use crate::writers::line::append as append_line;
#[cfg(test)]
#[path = "runtime/tests/clock.test.rs"]
pub(crate) mod placed_tests_clock;
#[cfg(test)]
#[path = "runtime/tests/file.test.rs"]
pub(crate) mod placed_tests_file;
#[cfg(test)]
#[path = "runtime/tests/folder.test.rs"]
pub(crate) mod placed_tests_folder;
#[cfg(test)]
#[path = "runtime/tests/line.test.rs"]
pub(crate) mod placed_tests_line;
#[cfg(test)]
mod tests {
    #[cfg(test)]
    pub(crate) use super::placed_tests_folder as folder;
}
