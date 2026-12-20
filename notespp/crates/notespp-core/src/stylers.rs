use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct WordStyle {
    pub name: String,
    pub style_id: usize,
    pub fg_color: Option<u32>,
    pub bg_color: Option<u32>,
    pub font_name: Option<String>,
    pub font_size: Option<i32>,
    pub bold: bool,
    pub italic: bool,
    pub keyword_class: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StylerTheme {
    pub global_styles: HashMap<String, WordStyle>,
    pub lexer_styles: HashMap<String, Vec<WordStyle>>,
}

/// Convert `RRGGBB` hex string to Scintilla's `0x00BBGGRR` integer format.
pub fn parse_hex_color(hex: &str) -> Option<u32> {
    let hex = hex.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let rgb = u32::from_str_radix(hex, 16).ok()?;
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    Some((b << 16) | (g << 8) | r)
}

fn parse_word_style(node: roxmltree::Node<'_, '_>) -> Option<WordStyle> {
    let name = node.attribute("name")?.to_string();
    let style_id = node
        .attribute("styleID")
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0);
    let fg_color = node.attribute("fgColor").and_then(parse_hex_color);
    let bg_color = node.attribute("bgColor").and_then(parse_hex_color);
    let font_name = node
        .attribute("fontName")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let font_size = node
        .attribute("fontSize")
        .and_then(|s| s.trim().parse::<i32>().ok())
        .filter(|&sz| sz > 0);
    let font_style = node
        .attribute("fontStyle")
        .and_then(|s| s.trim().parse::<u32>().ok())
        .unwrap_or(0);
    let bold = (font_style & 1) != 0;
    let italic = (font_style & 2) != 0;
    let keyword_class = node
        .attribute("keywordClass")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);

    Some(WordStyle {
        name,
        style_id,
        fg_color,
        bg_color,
        font_name,
        font_size,
        bold,
        italic,
        keyword_class,
    })
}

pub fn parse_stylers_xml(xml: &str) -> Result<StylerTheme, roxmltree::Error> {
    let doc = roxmltree::Document::parse(xml)?;
    let mut global_styles = HashMap::new();
    let mut lexer_styles = HashMap::new();

    if let Some(globals) = doc.descendants().find(|n| n.has_tag_name("GlobalStyles")) {
        for ws in globals.children().filter(|c| c.has_tag_name("WidgetStyle")) {
            if let Some(style) = parse_word_style(ws) {
                global_styles.insert(style.name.clone(), style);
            }
        }
    }

    for lt in doc.descendants().filter(|n| n.has_tag_name("LexerType")) {
        let Some(lexer_name) = lt.attribute("name") else {
            continue;
        };
        let mut styles = Vec::new();
        for ws in lt.children().filter(|c| c.has_tag_name("WordsStyle")) {
            if let Some(style) = parse_word_style(ws) {
                styles.push(style);
            }
        }
        lexer_styles.insert(lexer_name.to_string(), styles);
    }

    Ok(StylerTheme {
        global_styles,
        lexer_styles,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::DEFAULT_STYLERS_XML;

    #[test]
    fn parses_builtin_stylers_xml() {
        let theme = parse_stylers_xml(DEFAULT_STYLERS_XML).expect("parse stylers.model.xml");
        assert!(theme.global_styles.contains_key("Default Style"));
        assert!(theme.lexer_styles.contains_key("rust"));
        assert!(theme.lexer_styles.contains_key("python"));
        assert_eq!(parse_hex_color("FF0080"), Some(0x0080_00FF));
    }
}
