use std::collections::HashMap;

/// Mirror of `http::flash::render`. Keep in sync: `<p class="flash" role="status|alert">TEXT</p>`.
const FLASH_OPEN: &str = r#"<p class="flash" role=""#;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub(crate) enum FlashLevel {
    Info,
    Error,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Flash {
    pub(crate) level: FlashLevel,
    pub(crate) text: String,
}

impl Flash {
    pub(crate) fn new(level: FlashLevel, text: &str) -> Self {
        Self {
            level,
            text: text.to_owned(),
        }
    }
}

/// Every flash rendered on `page`, in order, HTML-decoded.
pub(crate) fn flashes(page: &str) -> Vec<Flash> {
    let mut found = Vec::new();
    let mut rest = page;
    while let Some(i) = rest.find(FLASH_OPEN) {
        rest = &rest[i + FLASH_OPEN.len()..];
        let role_end = rest.find('"').expect("unterminated flash role");
        let level = match &rest[..role_end] {
            "status" => FlashLevel::Info,
            "alert" => FlashLevel::Error,
            other => panic!("unknown flash role {other:?}"),
        };
        rest = &rest[role_end..];
        rest = &rest[rest.find('>').expect("unterminated flash tag") + 1..];
        let end = rest.find("</p>").expect("unterminated flash body");
        found.push(Flash {
            level,
            text: html_escape::decode_html_entities(&rest[..end]).into_owned(),
        });
        rest = &rest[end..];
    }
    found
}

/// Exactly one flash with this level and text (catches duplicates and wrong levels).
pub(crate) fn assert_flash(page: &str, level: FlashLevel, text: &str) {
    assert_eq!(
        flashes(page),
        [Flash::new(level, text)],
        "unexpected flash messages"
    );
}

pub(crate) fn assert_no_flash(page: &str) {
    let found = flashes(page);
    assert!(found.is_empty(), "expected no flash, got {found:?}");
}

/// Returns `name -> value` for every input with a `value` attribute inside the
/// form whose `action` equals `action`. Values are HTML-decoded.
pub(crate) fn form_fields(page: &str, action: &str) -> HashMap<String, String> {
    let marker = format!(r#"action="{action}""#);
    let start = page
        .find(&marker)
        .unwrap_or_else(|| panic!("form {action:?} not found"));
    let form = &page[start..];
    let mut rest = &form[..form.find("</form>").expect("unterminated <form>")];

    let mut fields = HashMap::new();
    while let Some(i) = rest.find(r#"name=""#) {
        rest = &rest[i + r#"name=""#.len()..];
        let name = &rest[..rest.find('"').expect("unterminated name attribute")];
        let tag_end = rest.find('>').expect("unterminated tag");
        let tag = &rest[..tag_end];
        if let Some(v) = tag.find(r#"value=""#) {
            let v = &tag[v + r#"value=""#.len()..];
            let value = &v[..v.find('"').expect("unterminated value attribute")];
            fields.insert(
                name.to_owned(),
                html_escape::decode_html_entities(value).into_owned(),
            );
        }
        rest = &rest[tag_end..];
    }
    fields
}
