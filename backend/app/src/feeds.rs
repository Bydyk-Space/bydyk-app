//! Fetching calendar feeds over the network. The engine decides which feeds
//! are due and what to make of the answer; this only makes the requests.
//!
//! A feed's address is a secret, so it is never logged and never put in an
//! error message.

use std::time::Duration;

use engine::feeds::Which;
use tauri::{AppHandle, Manager};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::commands::AppState;

/// How long one feed may take from connecting to the last byte.
const TIMEOUT: Duration = Duration::from_secs(30);
/// More than any real calendar; a guard against being sent something endless.
const MAX_BYTES: u64 = 20 * 1024 * 1024;
const MAX_REDIRECTS: u32 = 5;

/// How long after launch the first check for due feeds is made...
const FIRST_CHECK: Duration = Duration::from_secs(5);
/// ...and how often after that. Which feeds are actually due is the engine's call.
const CHECK_EVERY: Duration = Duration::from_secs(60);

/// Makes the requests. One per app, so connections are reused.
pub(crate) struct Fetcher {
    agent: Agent,
}

impl Fetcher {
    pub(crate) fn new() -> Self {
        // The system's TLS library and certificate store, so a feed behind a
        // company proxy works the way it does in the browser.
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = Agent::config_builder()
            .timeout_global(Some(TIMEOUT))
            .max_redirects(MAX_REDIRECTS)
            .user_agent("Daybook")
            .tls_config(tls)
            .build();
        Self {
            agent: config.into(),
        }
    }

    /// The text at `url`, or a message fit to show saying why it could not be had.
    fn fetch(&self, url: &str) -> Result<String, String> {
        let mut response = self.agent.get(url).call().map_err(|e| describe(&e))?;
        response
            .body_mut()
            .with_config()
            .limit(MAX_BYTES)
            .read_to_string()
            .map_err(|e| describe(&e))
    }
}

/// Words a failure without quoting the library's own text, which can contain
/// the address.
fn describe(error: &ureq::Error) -> String {
    match error {
        ureq::Error::StatusCode(401 | 403) => {
            "the server refused access; the address may have been revoked".to_string()
        }
        ureq::Error::StatusCode(404 | 410) => {
            "there is no calendar at that address any more".to_string()
        }
        ureq::Error::StatusCode(code) => format!("the server answered with error {code}"),
        ureq::Error::Timeout(_) => "the server took too long to answer".to_string(),
        ureq::Error::HostNotFound => {
            "the server could not be found; you may be offline".to_string()
        }
        ureq::Error::ConnectionFailed | ureq::Error::Io(_) => {
            "could not connect to the server; you may be offline".to_string()
        }
        ureq::Error::BodyExceedsLimit(_) => "the calendar is too large".to_string(),
        ureq::Error::TooManyRedirects | ureq::Error::RedirectFailed => {
            "the address redirects too many times".to_string()
        }
        ureq::Error::Tls(_) => "a secure connection could not be made".to_string(),
        ureq::Error::BadUri(_) => "the address is not valid".to_string(),
        _ => "the calendar could not be fetched".to_string(),
    }
}

/// Fetches the feeds `which` selects and hands each answer to the engine.
/// The vault is locked only to ask what to fetch and to store an answer,
/// never while waiting on the network. Returns how many feeds were tried.
pub(crate) fn refresh(state: &AppState, which: Which<'_>) -> engine::Result<usize> {
    let requests = state.vault().feed_requests(which)?;
    for request in &requests {
        let fetched = state.fetcher.fetch(&request.url);
        if let Err(reason) = &fetched {
            log::info!("feed {} was not fetched: {reason}", request.id);
        }
        state
            .vault()
            .record_feed(&request.id, fetched.as_deref().map_err(String::as_str))?;
    }
    Ok(requests.len())
}

/// Keeps the feeds up to date for as long as the app runs.
pub(crate) fn keep_fresh(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("feeds".to_string())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                let state = app.state::<AppState>();
                match refresh(&state, Which::Due) {
                    // Nothing due, or locked or not set up yet: nothing to do.
                    Ok(0) | Err(engine::Error::Locked) => {}
                    Ok(fetched) => log::debug!("fetched {fetched} calendar feeds"),
                    Err(e) => log::warn!("could not refresh the calendar feeds: {e}"),
                }
                std::thread::sleep(CHECK_EVERY);
            }
        });
    if let Err(e) = spawned {
        log::error!("calendar feeds will not refresh by themselves: {e}");
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    /// Serves one canned HTTP answer on a local port and returns its address.
    fn serve_once(status: &'static str, body: &'static str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
        let address = listener.local_addr().expect("address");
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut request = [0_u8; 2048];
            let _ = stream.read(&mut request).expect("read");
            let answer = format!(
                "HTTP/1.1 {status}\r\nContent-Type: text/calendar\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(answer.as_bytes()).expect("write");
        });
        format!("http://{address}/private/secret-token/basic.ics")
    }

    #[test]
    fn a_feed_is_fetched_as_text() {
        let url = serve_once("200 OK", "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n");
        let body = Fetcher::new().fetch(&url).expect("fetched");
        assert_eq!(body, "BEGIN:VCALENDAR\r\nEND:VCALENDAR\r\n");
    }

    #[test]
    fn a_failure_is_worded_without_the_address() {
        let url = serve_once("404 Not Found", "nothing here");
        let reason = Fetcher::new().fetch(&url).expect_err("refused");
        assert_eq!(reason, "there is no calendar at that address any more");

        // Nothing listens on this port.
        let reason = Fetcher::new()
            .fetch("http://127.0.0.1:9/private/secret-token/basic.ics")
            .expect_err("no server");
        assert!(!reason.contains("secret-token"), "{reason}");
        assert!(!reason.contains("127.0.0.1"), "{reason}");
    }

    /// Fetches a public calendar over HTTPS with the system's TLS. Needs the
    /// network, so it is run by hand:
    /// `cargo test -p app -- --ignored fetches_a_public_calendar`.
    /// Set `DAYBOOK_TEST_FEED_OUT` to a file path to keep what was fetched.
    #[test]
    #[ignore = "needs the network"]
    fn fetches_a_public_calendar_over_https() {
        let url = "https://calendar.google.com/calendar/ical/en.usa%23holiday%40group.v.calendar.google.com/public/basic.ics";
        let body = Fetcher::new().fetch(url).expect("fetched");
        assert!(body.contains("BEGIN:VCALENDAR"), "not a calendar");
        if let Ok(path) = std::env::var("DAYBOOK_TEST_FEED_OUT") {
            std::fs::write(path, &body).expect("write");
        }
    }
}
