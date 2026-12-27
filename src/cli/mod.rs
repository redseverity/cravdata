mod parser;
pub use parser::{CliAction, parse};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Default,
    Hash,
    File,
}
impl Mode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Default => "benchmark",
            Self::Hash => "hash",
            Self::File => "file",
        }
    }
}
