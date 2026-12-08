pub(crate) struct ConfirmationLinks {
    pub(crate) html_link: reqwest::Url,
    pub(crate) plain_text_link: reqwest::Url,
}

impl ConfirmationLinks {
    /// Extracts both links and rewrites their port to the test app's port.
    pub(crate) fn extract(email_request: &wiremock::Request, host_port: Option<u16>) -> Self {
        let body: serde_json::Value =
            serde_json::from_slice(&email_request.body).expect("email body is not JSON");
        let link = |field: &str| {
            let text = body[field]
                .as_str()
                .unwrap_or_else(|| panic!("email JSON has no {field}"));
            let mut url = reqwest::Url::parse(Self::extract_link(text))
                .unwrap_or_else(|e| panic!("invalid link in {field}: {e}"));
            url.set_port(host_port).expect("failed to set port");
            url
        };

        Self {
            html_link: link("HtmlBody"),
            plain_text_link: link("TextBody"),
        }
    }

    // "Welcome to our newsletter!<br />\
    // Click <a href=\"{}\">here</a> to confirm your subscription."
    //"Welcome to CATS!\nVisit {} to confirm your profile.",
    fn extract_link(input: &str) -> &str {
        const HREF: &str = "href=\"";
        let start = match input.find(HREF) {
            Some(i) => i + HREF.len(),
            None => input.find("http://").expect("body contains no link"),
        };
        let rest = &input[start..];
        let end = rest
            .find('"')
            .or_else(|| rest.find(char::is_whitespace))
            .unwrap_or(rest.len());

        &rest[..end]
    }
}
