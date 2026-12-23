//! The start page (`page.html`), one fixed response.
//!
//! It shows that the device answers over WebSocket, then sends Chromium to the https app, where WebGPU works, and
//! loads the app's bundle in place in other browsers.

use crate::http::APP_ORIGIN;

/// Sent before the page, and alone for `HEAD`.
///
/// The policy: scripts, styles and data only from the device and the app's origin; no other page may frame this one,
/// which would let it steer the user's clicks into the app.
pub const HEADERS: &str = concat!(
    "HTTP/1.1 200 OK\r\n",
    "Content-Type: text/html; charset=utf-8\r\n",
    "Cache-Control: no-store\r\n",
    "Connection: close\r\n",
    "X-Content-Type-Options: nosniff\r\n",
    "Referrer-Policy: no-referrer\r\n",
    "Content-Security-Policy: default-src 'none'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'; ",
    "script-src 'unsafe-inline' 'wasm-unsafe-eval' ",
    env!("WW_APP_SITE"),
    "; ",
    "style-src 'unsafe-inline' ",
    env!("WW_APP_SITE"),
    "; ",
    "img-src data: blob: ",
    env!("WW_APP_SITE"),
    "; font-src ",
    env!("WW_APP_SITE"),
    "; ",
    "worker-src blob:; connect-src ws: ",
    env!("WW_APP_SITE"),
    "\r\n",
    "\r\n"
);

/// The page with `{{field}}` where a field of [`Page`] goes.
const TEMPLATE: &str = include_str!("page.html");

/// What the page says about a product.
///
/// The texts go into the page's HTML and script as they are, so they are constants of the firmware and hold no
/// markup, quotes or backslashes.
#[derive(Copy, Clone, Debug)]
pub struct Page {
    /// Title and heading, "Portwright".
    pub name: &'static str,
    /// What the device is called in a sentence, "adapter" for "the adapter".
    pub noun: &'static str,
    /// Address of the documentation.
    pub docs: &'static str,
    /// The app's directory under `/ui/` of the app's origin: the name and `major.minor` of the API the firmware
    /// serves, "portwright-0.13". The app is published per API version; a test of the product holds this to it.
    pub app: &'static str,
    /// The command line tool that works without the app.
    pub tool: &'static str,
}

impl Page {
    /// The page in pieces, in order.
    pub fn parts(&self) -> impl Iterator<Item = &'static str> {
        let page = *self;
        // text and field names take turns
        TEMPLATE.split("{{").flat_map(move |piece| {
            let (field, text) = match piece.split_once("}}") {
                Some((name, text)) => (page.field(name), text),
                None => ("", piece),
            };
            [field, text]
        })
    }

    fn field(&self, name: &str) -> &'static str {
        match name {
            "site" => APP_ORIGIN,
            "name" => self.name,
            "noun" => self.noun,
            "docs" => self.docs,
            "app" => self.app,
            "tool" => self.tool,
            _ => {
                debug_assert!(false, "page.html has an unknown field");
                ""
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::http::WS_PATH;
    use std::string::String;

    const PAGE: Page = Page {
        name: "Thing",
        noun: "gadget",
        docs: "https://example.com/thing/",
        app: "thing-1.2",
        tool: "thingctl",
    };

    #[test]
    fn every_field_is_filled_in() {
        let body: String = PAGE.parts().collect();
        assert!(!body.contains("{{") && !body.contains("}}"));
        assert!(body.starts_with("<!doctype html>") && body.ends_with("</html>\n"));
        for text in [
            "<title>Thing</title>",
            "<h1>Thing</h1>",
            "Connecting to the gadget…",
            "href=\"https://example.com/thing/\"",
            "site + \"/ui/thing-1.2/scopewright.js\"",
            "The thingctl command line tool",
        ] {
            assert!(body.contains(text), "{text}");
        }
    }

    #[test]
    fn page_and_policy_name_the_origin_that_may_connect() {
        let body: String = PAGE.parts().collect();
        assert!(body.contains(&std::format!("const site = \"{APP_ORIGIN}\"")));
        assert!(HEADERS.contains(APP_ORIGIN));
        assert!(TEMPLATE.contains(&std::format!("location.host + \"{WS_PATH}\"")));
    }

    #[test]
    fn headers_end_with_an_empty_line() {
        assert_eq!(HEADERS.find("\r\n\r\n"), Some(HEADERS.len() - 4));
    }
}
