use std::time::SystemTime;

/// A label map, sorted for stable output.
pub type Labels = std::collections::BTreeMap<String, String>;

/// A device of the account, by its name (the hardware serial).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Device {
    pub name: String,
    /// `None` when not asked for (listing names only).
    pub labels: Option<Labels>,
    /// When it was created in the account -- for a device that
    /// bootstrapped, when it enrolled. `None` when not asked for, or not
    /// recorded (a device older than the platform keeping it).
    pub enrolled_at: Option<SystemTime>,
    /// The URNs of the certificates it reaches the platform with -- more
    /// than one while it rotates its credential. `None` when not asked for
    /// (a listing).
    pub certificates: Option<Vec<String>>,
}

/// Whether a device is connected to the platform's access tier, and with
/// which sessions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStatus {
    pub connected: bool,
    /// Where the answer comes from: the last state the access tier reported
    /// (immediate, possibly a few minutes behind), or its replicas asked
    /// just now (exact).
    pub source: StatusSource,
    /// When the access tier last reported on the device; `None` for a live
    /// answer, or a device that never connected.
    pub updated_at: Option<SystemTime>,
    /// The last state said connected but was not refreshed in time: the
    /// device is reported as not connected, since nothing confirms it is.
    pub stale: bool,
    pub sessions: Vec<DeviceSession>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusSource {
    Shadow,
    Live,
}

impl StatusSource {
    pub fn as_str(self) -> &'static str {
        match self {
            StatusSource::Shadow => "shadow",
            StatusSource::Live => "live",
        }
    }
}

/// A session the access tier holds for a device: two, briefly, while it
/// reconnects before its previous socket is reaped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceSession {
    pub session: String,
    /// The certificate the session was opened with; empty when not said.
    pub certificate: String,
    pub opened_at: Option<SystemTime>,
    /// The last time the device sent anything.
    pub last_heard: Option<SystemTime>,
    pub channels_open: u32,
    /// It has reached its lifetime and takes no new channels.
    pub draining: bool,
}

/// A device the account manufactured: its factory record, by the same
/// name (the hardware serial) its operational one has once it enrolls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FactoryDevice {
    pub name: String,
    /// The URN of the account it was assigned to; `None` while it is
    /// still in stock.
    pub owner: Option<String>,
    /// `None` when not asked for (a listing).
    pub labels: Option<Labels>,
    /// The URN of the certificate it was built with (its IDevID); `None`
    /// when not asked for (a listing).
    pub certificate: Option<String>,
    /// When it was manufactured; `None` when not recorded (a device older
    /// than the platform keeping it).
    pub created_at: Option<SystemTime>,
}

#[derive(Debug, thiserror::Error)]
#[error("invalid label {0:?}: expected key=value")]
pub struct InvalidLabel(pub String);

/// `key=value` pairs, as every `--label`/`--selector` takes them. Here
/// rather than in a transport so that labels select devices the same way
/// wherever they do (`rmra device ls`, `rmra deploy --selector`). The value
/// may be empty or hold `=`; the key may not be empty.
pub fn parse_labels<S: AsRef<str>>(pairs: &[S]) -> Result<Labels, InvalidLabel> {
    pairs
        .iter()
        .map(|pair| {
            let pair = pair.as_ref();
            match pair.split_once('=') {
                Some((key, value)) if !key.is_empty() => Ok((key.to_owned(), value.to_owned())),
                _ => Err(InvalidLabel(pair.to_owned())),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_key_value_pairs() {
        assert_eq!(
            parse_labels(&["board=rp5", "note=a=b", "empty="]).unwrap(),
            Labels::from([
                ("board".into(), "rp5".into()),
                ("empty".into(), String::new()),
                ("note".into(), "a=b".into()),
            ])
        );
        assert_eq!(parse_labels(&["=rp5"]).unwrap_err().0, "=rp5");
        assert_eq!(parse_labels(&["board"]).unwrap_err().0, "board");
    }
}
