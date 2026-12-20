pub mod encoding;
pub mod eol;
pub mod langs;
pub mod search;
pub mod session;
pub mod stylers;
pub mod tabs;

pub const DEFAULT_LANGS_XML: &str =
    include_str!("../../../../PowerEditor/src/langs.model.xml");
pub const DEFAULT_STYLERS_XML: &str =
    include_str!("../../../../PowerEditor/src/stylers.model.xml");
