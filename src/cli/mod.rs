mod parser;
pub use parser::{parse, CliAction};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode { Default, Hash, File, Pdf }
impl Mode {
    pub const fn as_str(self) -> &'static str {
        match self { Self::Default => "default", Self::Hash => "hash", Self::File => "file", Self::Pdf => "pdf" }
    }
}
