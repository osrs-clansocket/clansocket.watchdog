#[path = "core/grammars/argument.grammar.rs"]
pub(crate) mod placed_grammars_argument;
#[path = "core/grammars/setting.grammar.rs"]
pub(crate) mod placed_grammars_setting;
#[path = "runtime/readers/argument.reader.rs"]
pub(crate) mod placed_readers_argument;
#[path = "runtime/readers/setting.reader.rs"]
pub(crate) mod placed_readers_setting;
#[path = "core/types/argument.types.rs"]
pub(crate) mod placed_types_argument;
#[path = "core/types/exit.types.rs"]
pub(crate) mod placed_types_exit;
#[path = "core/types/fault.types.rs"]
pub(crate) mod placed_types_fault;
#[path = "core/types/setting.types.rs"]
pub(crate) mod placed_types_setting;
pub(crate) mod grammars {
    pub(crate) use super::placed_grammars_argument as argument;
    pub(crate) use super::placed_grammars_setting as setting;
}
pub(crate) mod readers {
    pub(crate) use super::placed_readers_argument as argument;
    pub(crate) use super::placed_readers_setting as setting;
}
pub(crate) mod types {
    pub(crate) use super::placed_types_argument as argument;
    pub(crate) use super::placed_types_exit as exit;
    pub(crate) use super::placed_types_fault as fault;
    pub(crate) use super::placed_types_setting as setting;
}
pub use crate::grammars::argument::read as read_arguments;
pub use crate::readers::argument::passed;
pub use crate::readers::setting::read as read_settings;
pub use crate::readers::setting::read_with as read_settings_with;
pub use crate::types::argument::Command;
pub use crate::types::argument::Flag;
pub use crate::types::argument::Group;
pub use crate::types::argument::Kind;
pub use crate::types::argument::Limit;
pub use crate::types::argument::Value;
pub use crate::types::argument::Values;
pub use crate::types::exit::Exit;
pub use crate::types::fault::Fault;
pub use crate::types::setting::Secret;
pub use crate::types::setting::Setting;
pub use crate::types::setting::Settings;
#[cfg(test)]
#[path = "core/tests/argument.test.rs"]
pub(crate) mod placed_tests_argument;
#[cfg(test)]
#[path = "core/tests/exit.test.rs"]
pub(crate) mod placed_tests_exit;
#[cfg(test)]
#[path = "core/tests/setting.test.rs"]
pub(crate) mod placed_tests_setting;
#[cfg(test)]
mod tests {}
