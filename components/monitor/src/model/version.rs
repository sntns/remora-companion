use std::time::SystemTime;

use serde_json::Value;

use super::Document;

/// The image a device runs, as its `system` document reports it (the
/// boot's `/.version`): what `rmra device version` shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageVersion {
    /// The image's version, as built: `hub-2026.11.09-g355f52a`.
    pub version: String,
    /// The release it is a build of, when it is one: `1.4.0`.
    pub semver: Option<String>,
    pub machine: Option<String>,
    pub build_date: Option<String>,
    /// The slot it booted from.
    pub slot: Option<String>,
    /// When the device reported it.
    pub reported_at: SystemTime,
}

impl ImageVersion {
    /// The version a `system` document reports; `None` when it says none
    /// (not a Remora image, or `/.version` unreadable).
    pub fn of(system: &Document) -> Option<Self> {
        let boot = system.body.get("boot")?;
        let text = |key: &str| {
            boot.get(key)
                .and_then(Value::as_str)
                .filter(|text| !text.is_empty())
                .map(str::to_owned)
        };
        Some(Self {
            version: text("version")?,
            semver: text("semver"),
            machine: text("machine"),
            build_date: text("build-date"),
            slot: text("slot"),
            reported_at: system.captured_at,
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn system(body: Value) -> Document {
        Document {
            name: "system".into(),
            schema: "remora-monitoring-system-v1".into(),
            captured_at: SystemTime::UNIX_EPOCH,
            boot_id: None,
            seq: None,
            body,
        }
    }

    #[test]
    fn reads_the_boot_s_version() {
        let version = ImageVersion::of(&system(json!({"boot": {
            "slot": "b",
            "version": "hub-2026.11.09-g355f52a",
            "semver": "1.4.0",
            "machine": "v2",
            "build-date": "2026-11-09T07:01:46Z",
        }})))
        .unwrap();
        assert_eq!(version.version, "hub-2026.11.09-g355f52a");
        assert_eq!(version.semver.as_deref(), Some("1.4.0"));
        assert_eq!(version.slot.as_deref(), Some("b"));
        assert_eq!(version.build_date.as_deref(), Some("2026-11-09T07:01:46Z"));
    }

    #[test]
    fn no_version_without_one() {
        assert_eq!(ImageVersion::of(&system(json!({"cpu": {}}))), None);
        assert_eq!(
            ImageVersion::of(&system(json!({"boot": {"slot": "a"}}))),
            None
        );
        assert_eq!(
            ImageVersion::of(&system(json!({"boot": {"version": ""}}))),
            None
        );
    }
}
