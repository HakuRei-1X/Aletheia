//! User-initiated reports only. No chat, editor state or model access.
use serde::{Deserialize, Serialize};
use std::{io::Write, process::Stdio};

const VERSION: &str = env!("CARGO_PKG_VERSION");
const HOST: Option<&str> = option_env!("SL_ENVY_REPORT_HOST");
const FAILED: &str = "Delivery could not be confirmed. You can copy the report instead.";

fn destination(host: Option<&str>) -> Option<&str> {
    host.filter(|s| {
        s.len() <= 253
            && s.contains('.')
            && s.rsplit('.')
                .next()
                .is_some_and(|tld| tld.bytes().all(|b| b.is_ascii_alphabetic()))
            && s.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
    })
}

#[tauri::command]
pub fn report_host() -> Option<&'static str> {
    destination(HOST)
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Report {
    version: String,
    category: String,
    context: String,
    note: String,
}

impl Report {
    fn payload(&self) -> Result<Vec<u8>, String> {
        if self.version != VERSION
            || !matches!(
                self.category.as_str(),
                "Harmful response" | "Unintended edit" | "Privacy concern" | "Other safety concern"
            )
            || !matches!(
                self.context.as_str(),
                "Reply" | "Draft" | "Preview" | "Kept draft" | "Error"
            )
            || self.note.chars().count() > 1200
            || self
                .note
                .chars()
                .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
        {
            return Err("Check the report fields before sending.".into());
        }
        serde_json::to_vec(self).map_err(|_| FAILED.into())
    }
}

fn receipt(response: &[u8]) -> Result<String, String> {
    // The receiver returns a random reference only after storage succeeds.
    let id = std::str::from_utf8(response).unwrap_or_default();
    if id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(id.into())
    } else {
        Err(FAILED.into())
    }
}

fn deliver(host: &str, data: &[u8]) -> Result<String, String> {
    #[cfg(windows)]
    let curl = std::path::PathBuf::from(std::env::var_os("SystemRoot").ok_or(FAILED)?)
        .join("System32")
        .join("curl.exe");
    #[cfg(not(windows))]
    let curl = "curl";
    let mut child = sl_envy_engine::media::background_command(curl)
        .args([
            "--disable",
            "--silent",
            "--fail",
            "--proto",
            "=https",
            "--max-time",
            "12",
            "--max-filesize",
            "1024",
            "--header",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "--write-out",
            "%{http_code}",
        ])
        .arg(format!("https://{host}/v1/celine-reports"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| FAILED)?;
    let sent = child.stdin.take().ok_or(FAILED)?.write_all(data);
    let output = child.wait_with_output().map_err(|_| FAILED)?;
    if sent.is_err() || !output.status.success() {
        return Err(FAILED.into());
    }
    receipt(output.stdout.strip_suffix(b"201").ok_or(FAILED)?)
}

#[tauri::command]
pub async fn send_safety_report(report: Report) -> Result<String, String> {
    let host =
        report_host().ok_or("This build has no reporting inbox. Copy the report instead.")?;
    let data = report.payload()?;
    tauri::async_runtime::spawn_blocking(move || deliver(host, &data))
        .await
        .map_err(|_| FAILED)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_fixed_host_can_receive_reports() {
        assert_eq!(destination(None), None);
        for host in [
            "",
            "example.com/private",
            "user@example.com",
            "localhost",
            "127.0.0.1",
            "https://example.com",
            "example.com?token=a",
            "a..com",
            "-x.com",
        ] {
            assert!(destination(Some(host)).is_none());
        }
        assert_eq!(
            destination(Some("reports.example.org")),
            Some("reports.example.org")
        );
    }
    #[test]
    fn reports_exclude_implicit_chat_and_project_data() {
        let mut report = Report {
            version: VERSION.into(),
            category: "Privacy concern".into(),
            context: "Draft".into(),
            note: "Unexpected text".into(),
        };
        let mut value: serde_json::Value =
            serde_json::from_slice(&report.payload().unwrap()).unwrap();
        assert_eq!(value.as_object().unwrap().len(), 4);
        value["history"] = "personal".into();
        assert!(serde_json::from_value::<Report>(value).is_err());
        report.note = "a".repeat(1201);
        assert!(report.payload().is_err());
        report.note.clear();
        report.category = "not a category".into();
        assert!(report.payload().is_err());
    }
    #[test]
    fn only_display_an_inbox_reference() {
        assert!(receipt(b"ok").is_err());
        assert!(receipt(b"<html>untrusted</html>").is_err());
        assert!(receipt(b"12345678901234567890abcdefABCDEF").is_ok());
    }
}
