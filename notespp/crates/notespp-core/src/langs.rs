use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct LanguageDef {
    pub name: String,
    pub exts: Vec<String>,
    pub keywords: HashMap<String, String>,
}

pub fn parse_langs_xml(xml: &str) -> Result<Vec<LanguageDef>, roxmltree::Error> {
    let doc = roxmltree::Document::parse(xml)?;
    let mut langs = Vec::new();
    for node in doc.descendants().filter(|n| n.has_tag_name("Language")) {
        let Some(name) = node.attribute("name") else {
            continue;
        };
        let exts = node
            .attribute("ext")
            .unwrap_or("")
            .split_whitespace()
            .map(|s| s.to_ascii_lowercase())
            .collect();

        let mut keywords = HashMap::new();
        for kw in node.children().filter(|c| c.has_tag_name("Keywords")) {
            if let Some(kw_name) = kw.attribute("name") {
                let text = kw.text().unwrap_or("").trim();
                if !text.is_empty() {
                    keywords.insert(kw_name.to_string(), text.to_string());
                }
            }
        }
        langs.push(LanguageDef {
            name: name.to_string(),
            exts,
            keywords,
        });
    }
    Ok(langs)
}

/// Maps Notepad++ `Language/@name` to Lexilla's `CreateLexer` name.
pub fn lexilla_name_for(npp_lang: &str) -> Option<&'static str> {
    let mapped = match npp_lang {
        "normal" | "txt" | "" => return None,
        "c" | "cpp" | "cs" | "objc" | "java" | "javascript" | "javascript.js" | "typescript"
        | "rc" | "flash" => "cpp",
        "html" => "hypertext",
        "php" => "phpscript",
        "ini" => "props",
        "shell" | "bash" => "bash",
        "tex" => "latex",
        "javascript_embedded" => "cpp",
        "python" => "python",
        "rust" => "rust",
        "json" => "json",
        "json5" => "json",
        "xml" => "xml",
        "sql" => "sql",
        "css" => "css",
        "yaml" => "yaml",
        "markdown" => "markdown",
        "lua" => "lua",
        "perl" => "perl",
        "ruby" => "ruby",
        "makefile" => "makefile",
        "diff" => "diff",
        "batch" => "batch",
        "cmake" => "cmake",
        "asm" => "asm",
        "powershell" => "powershell",
        "toml" => "props",
        other => return leak_static_known_or_none(other),
    };
    Some(mapped)
}

fn leak_static_known_or_none(_other: &str) -> Option<&'static str> {
    None
}

pub fn detect_language_by_extension<'a>(langs: &'a [LanguageDef], ext: &str) -> Option<&'a LanguageDef> {
    let ext_lower = ext.trim_start_matches('.').to_ascii_lowercase();
    if ext_lower.is_empty() {
        return None;
    }
    langs.iter().find(|l| l.exts.iter().any(|e| e == &ext_lower))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_LANGS_XML;

    #[test]
    fn parses_builtin_langs_xml() {
        let langs = parse_langs_xml(DEFAULT_LANGS_XML).expect("parse langs.model.xml");
        assert!(langs.len() > 50, "got {} langs", langs.len());
        let rust = detect_language_by_extension(&langs, "rs").expect("rust");
        assert_eq!(rust.name, "rust");
        assert!(rust.keywords.contains_key("instre1"));
        let py = detect_language_by_extension(&langs, ".PY").expect("python");
        assert_eq!(py.name, "python");
    }
}
