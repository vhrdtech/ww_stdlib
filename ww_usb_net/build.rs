//! The web origin of the app that the start page loads. `WW_DEV_APP_SITE` names another one, so an app that is not
//! published can be tried on a device. A release build refuses it: whoever serves that origin gets the whole API.

use std::env;

const SITE: &str = "https://scopewright.vhrd.tech";
const VAR: &str = "WW_DEV_APP_SITE";

fn main() {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed={VAR}");
    let site = match env::var(VAR) {
        Ok(site) => {
            assert!(
                env::var("PROFILE").as_deref() != Ok("release"),
                "{VAR} is for dev builds: a release loads the app from {SITE} only"
            );
            assert!(
                is_origin(&site),
                "{VAR}={site}: expected scheme, host and port, such as http://10.1.2.2:8000"
            );
            println!("cargo::warning=the start page loads the app from {site} ({VAR})");
            site
        }
        Err(_) => SITE.to_owned(),
    };
    println!("cargo::rustc-env=WW_APP_SITE={site}");
}

/// `http://` or `https://`, then a host and maybe a port: the text goes into the page's script and its policy.
fn is_origin(site: &str) -> bool {
    site.strip_prefix("http://")
        .or_else(|| site.strip_prefix("https://"))
        .is_some_and(|host| {
            !host.is_empty()
                && host
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b".-:".contains(&b))
        })
}
