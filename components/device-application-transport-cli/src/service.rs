use std::{collections::HashMap, time::SystemTime};

use error_stack::{Report, ResultExt};
use remora_context::model::ContextOverride;
use remora_device::{
    application::DeviceService,
    model::{parse_labels, Device, DeviceStatus, FactoryDevice, Labels},
};
use remora_monitor::{
    application::MonitorService,
    model::{ImageVersion, SYSTEM},
};
use remora_tui as tui;
use serde_json::json;

use crate::error::{device_error, monitor_error, prompt_error, Error, Result};

#[derive(clap::Subcommand)]
pub enum Command {
    /// List the account's devices and their labels.
    #[command(visible_alias = "ls")]
    List {
        /// Only devices carrying this label (key=value); repeatable, all
        /// must match.
        #[arg(long = "label", value_name = "KEY=VALUE")]
        labels: Vec<String>,
        /// Also list the devices the account manufactured that have no
        /// device yet (not enrolled): their factory record only. --label
        /// picks those by their factory labels. Adds when each device was
        /// manufactured.
        #[arg(long)]
        with_factory_devices: bool,
        /// Add whether each device is connected, as the platform last knew
        /// it (`rmra device status`): a call per device.
        #[arg(long)]
        with_status: bool,
        /// Add the version each device runs, as it last reported it (`rmra
        /// device version`): a couple of calls per device.
        #[arg(long)]
        with_version: bool,
        /// All of the above: --with-status and --with-version.
        #[arg(long)]
        with_all: bool,
        /// Where the versions are read from (as `device version --bucket`).
        #[arg(
            long,
            hide = true,
            env = "RMRA_MONITOR_BUCKET",
            value_name = "NAME",
            default_value = VERSION_BUCKET
        )]
        bucket: String,
        /// `table` for humans, `json` for scripts.
        #[arg(long, default_value = "table")]
        format: Format,
        /// Only print device names (one call, however many devices).
        #[arg(short, long, conflicts_with_all = ["with_status", "with_version", "with_all"])]
        quiet: bool,
    },

    /// Show a device: its labels, when it enrolled, the certificates it
    /// reaches the platform with.
    Show {
        #[arg(add = remora_completion::values(remora_completion::Kind::Device))]
        name: String,
        /// `table` for humans, `json` for scripts.
        #[arg(long, default_value = "table")]
        format: Format,
    },

    /// Set or remove a device's labels; its other labels stay.
    Label {
        #[arg(add = remora_completion::values(remora_completion::Kind::Device))]
        name: String,
        /// key=value to set; repeatable.
        #[arg(value_name = "KEY=VALUE")]
        set: Vec<String>,
        /// A label key to remove; repeatable.
        #[arg(long = "unset", value_name = "KEY")]
        unset: Vec<String>,
    },

    /// Whether a device is connected to the platform, with which sessions,
    /// and the version it runs. By default, the last state the platform
    /// knows: immediate, refreshed every few minutes while connected.
    Status {
        #[arg(add = remora_completion::values(remora_completion::Kind::Device))]
        name: String,
        /// Ask the platform now rather than read its last known state:
        /// exact (right after a restart), but a device not connected takes
        /// a couple of seconds to be reported so.
        #[arg(long)]
        live: bool,
        /// Where the version is read from (as `device version --bucket`);
        /// hidden: the default is remora's own.
        #[arg(
            long,
            hide = true,
            env = "RMRA_MONITOR_BUCKET",
            value_name = "NAME",
            default_value = VERSION_BUCKET
        )]
        bucket: String,
        /// `table` for humans, `json` for scripts.
        #[arg(long, default_value = "table")]
        format: Format,
    },

    /// The version of the image a device runs, as it last reported it (its
    /// `system` monitoring document's latest).
    Version {
        #[arg(add = remora_completion::values(remora_completion::Kind::Device))]
        name: String,
        #[command(flatten)]
        monitoring: Monitoring,
        /// `text` for the version alone, `json` for its details (release,
        /// machine, build date, boot slot, when reported).
        #[arg(long, default_value = "text")]
        format: VersionFormat,
    },

    /// Delete devices from the platform: their operational record only --
    /// the factory one stays, so a device can enroll again.
    #[command(visible_alias = "rm")]
    Remove {
        #[arg(required = true)]
        #[arg(add = remora_completion::values(remora_completion::Kind::Device))]
        names: Vec<String>,
        /// Don't ask for confirmation.
        #[arg(short, long)]
        force: bool,
    },
}

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum Format {
    Table,
    Json,
}

/// Where the platform keeps what remora's own pipeline stores of a device,
/// its `system` document among it: the version is read there.
const VERSION_BUCKET: &str = "remora-device";

#[derive(Clone, Copy, clap::ValueEnum)]
pub enum VersionFormat {
    Text,
    Json,
}

/// Where the version is read from: what devices report, as `rmra monitor`
/// reads it.
#[derive(clap::Args)]
pub struct Monitoring {
    /// The time series bucket the account stores what its devices send in;
    /// hidden: the default is remora's own.
    #[arg(
        long,
        hide = true,
        env = "RMRA_MONITOR_BUCKET",
        value_name = "NAME",
        default_value = VERSION_BUCKET
    )]
    bucket: String,
}

pub async fn run(
    command: Command,
    service: &DeviceService,
    monitor: &MonitorService,
    over: Option<&ContextOverride>,
) -> Result<()> {
    match command {
        Command::List {
            labels,
            with_factory_devices,
            with_status,
            with_version,
            with_all,
            bucket,
            format,
            quiet,
        } => {
            let with = Extras {
                status: with_status || with_all,
                version: with_version || with_all,
            };
            let filter = parse_labels(&labels)
                .map_err(Report::new)
                .change_context(Error::Labels)?;
            let spinner = (!quiet).then(|| tui::Spinner::start("Listing devices"));
            // With factory devices: those not enrolled, and every record,
            // for when the enrolled ones were manufactured.
            let everything = Labels::new();
            let (devices, waiting, made) = if with_factory_devices {
                let (devices, waiting, made) = futures_util::join!(
                    service.list(over, &filter, !quiet),
                    service.list_factory(over, &filter, true),
                    service.list_factory(over, &everything, false)
                );
                (devices, Some(waiting), Some(made))
            } else {
                (service.list(over, &filter, !quiet).await, None, None)
            };
            let devices = devices.map_err(device_error)?;
            let waiting = waiting.transpose().map_err(device_error)?;
            let made = made.transpose().map_err(device_error)?;
            drop(spinner);
            let manufactured: HashMap<_, _> = made
                .unwrap_or_default()
                .into_iter()
                .filter_map(|device| Some((device.name, device.created_at?)))
                .collect();
            let rows = rows(devices, waiting.unwrap_or_default(), &manufactured);
            let extras = if with.status || with.version {
                let spinner = (!quiet).then(|| {
                    tui::Spinner::start(match (with.status, with.version) {
                        (true, true) => "Reading their status and version",
                        (true, false) => "Reading their status",
                        _ => "Reading their version",
                    })
                });
                let names: Vec<String> = rows
                    .iter()
                    .filter(|row| matches!(row, Row::Device { .. }))
                    .map(|row| row.name().to_owned())
                    .collect();
                let extras = extras(service, monitor, over, &bucket, names, with).await;
                drop(spinner);
                extras
            } else {
                HashMap::new()
            };
            if quiet {
                rows.iter().for_each(|row| println!("{}", row.name()));
                return Ok(());
            }
            match format {
                Format::Json => print_json(&json!(rows
                    .iter()
                    .map(|row| {
                        let mut value = row.json(with_factory_devices);
                        let extra = extras.get(row.name());
                        if with.status {
                            value["status"] = extra
                                .and_then(|extra| extra.status.as_ref()?.as_ref().ok())
                                .map_or(serde_json::Value::Null, status_json);
                        }
                        if with.version {
                            value["version"] = extra
                                .and_then(|extra| extra.version.as_ref()?.as_ref().ok())
                                .map_or(serde_json::Value::Null, version_json);
                        }
                        value
                    })
                    .collect::<Vec<_>>())),
                Format::Table if rows.is_empty() => {
                    tui::info(match (filter.is_empty(), with_factory_devices) {
                        (true, false) => "No device in this account.",
                        (true, true) => {
                            "No device in this account, and none made that waits for one."
                        }
                        (false, _) => "No device matches these labels.",
                    })
                }
                Format::Table => {
                    let mut headers = vec!["name", "labels"];
                    if with_factory_devices {
                        headers.extend(["state", "created"]);
                    }
                    headers.push("enrolled");
                    if with.status {
                        headers.push("status");
                    }
                    if with.version {
                        headers.push("version");
                    }
                    let mut table = tui::Table::new(headers);
                    for row in &rows {
                        // Toned cells go through the table, not as escape
                        // codes: those would count in the column widths.
                        let mut cells = vec![(row.name().to_owned(), None)];
                        match row {
                            Row::Device { device, created_at } => {
                                cells.push((labels_line(device.labels.iter().flatten()), None));
                                if with_factory_devices {
                                    cells.push(("enrolled".to_owned(), Some(tui::Tone::Good)));
                                    cells.push((time_cell(*created_at), None));
                                }
                                cells.push((time_cell(device.enrolled_at), None));
                            }
                            Row::Factory(device) => {
                                let (state, tone) = factory_state(device);
                                cells.push((String::new(), None));
                                cells.push((state.to_owned(), Some(tone)));
                                cells.push((time_cell(device.created_at), None));
                                cells.push((String::new(), None));
                            }
                        }
                        // A factory record has neither: empty cells.
                        let extra = extras.get(row.name());
                        if with.status {
                            cells.push(match extra.and_then(|extra| extra.status.as_ref()) {
                                Some(status) => status_cell(status),
                                None => (String::new(), None),
                            });
                        }
                        if with.version {
                            cells.push(match extra.and_then(|extra| extra.version.as_ref()) {
                                Some(Ok(version)) => (version.version.clone(), None),
                                Some(Err(_)) => ("?".to_owned(), Some(tui::Tone::Idle)),
                                None => (String::new(), None),
                            });
                        }
                        table.row_toned(cells);
                    }
                    table.print();
                }
            }
            Ok(())
        }
        Command::Show { name, format } => {
            let device = service.get(over, &name).await.map_err(device_error)?;
            let certificates = device.certificates.clone().unwrap_or_default();
            match format {
                Format::Json => print_json(&json!({
                    "name": device.name,
                    "labels": device.labels,
                    "enrolledAt": device.enrolled_at.map(tui::timestamp_utc),
                    "certificates": certificates,
                })),
                Format::Table => {
                    let mut lines = Vec::new();
                    if let Some(enrolled_at) = device.enrolled_at {
                        lines.push(format!("enrolled      {}", tui::timestamp(enrolled_at)));
                    }
                    let labels = labels_line(device.labels.iter().flatten());
                    lines.push(format!(
                        "labels        {}",
                        if labels.is_empty() {
                            tui::dim("none")
                        } else {
                            labels
                        }
                    ));
                    for (index, certificate) in certificates.iter().enumerate() {
                        let label = if index == 0 { "certificate" } else { "" };
                        lines.push(format!("{label:<13} {certificate}"));
                    }
                    tui::note(
                        format!("Device {}", tui::accent(&device.name)),
                        lines.join("\n"),
                    );
                }
            }
            Ok(())
        }
        Command::Label { name, set, unset } => {
            if set.is_empty() && unset.is_empty() {
                return Err(Report::new(Error::Labels)
                    .attach("give labels to set (key=value) or --unset KEY"));
            }
            let set = parse_labels(&set)
                .map_err(Report::new)
                .change_context(Error::Labels)?;
            let device = service
                .label(over, &name, &set, &unset)
                .await
                .map_err(device_error)?;
            let labels = labels_line(device.labels.iter().flatten());
            tui::success(format!(
                "Labels of {}: {}",
                tui::accent(&name),
                if labels.is_empty() {
                    tui::dim("none")
                } else {
                    labels
                }
            ));
            Ok(())
        }
        Command::Status {
            name,
            live,
            bucket,
            format,
        } => {
            let spinner = tui::Spinner::start(if live {
                "Asking the platform"
            } else {
                "Reading the device's status"
            });
            let (status, version) = futures_util::join!(
                service.status(over, &name, live),
                image_version(monitor, over, &bucket, &name)
            );
            drop(spinner);
            let status = status.map_err(device_error)?;
            // The version is a bonus here: a device that never reported one
            // still has a status.
            let version = version.map_err(|report| report.current_context().to_string());
            match format {
                Format::Json => {
                    let mut value = json!({ "name": name });
                    if let (Some(value), serde_json::Value::Object(status)) =
                        (value.as_object_mut(), status_json(&status))
                    {
                        value.extend(status);
                    }
                    value["version"] = version
                        .as_ref()
                        .ok()
                        .map_or(serde_json::Value::Null, version_json);
                    print_json(&value)
                }
                Format::Table => tui::note(
                    format!("Device {}", tui::accent(&name)),
                    status_lines(&status, &version).join("\n"),
                ),
            }
            Ok(())
        }
        Command::Version {
            name,
            monitoring,
            format,
        } => {
            let version = image_version(monitor, over, &monitoring.bucket, &name).await?;
            match format {
                VersionFormat::Text => println!("{}", version.version),
                VersionFormat::Json => print_json(&version_json(&version)),
            }
            Ok(())
        }
        Command::Remove { names, force } => {
            for name in names {
                if !force && tui::interactive() {
                    let question = format!(
                        "Delete device {} from the platform? It loses its access until it \
                         enrolls again.",
                        tui::accent(&name)
                    );
                    if !tui::confirm(question)
                        .initial_value(false)
                        .interact()
                        .map_err(prompt_error)?
                    {
                        tui::info(format!("Kept {}", tui::accent(&name)));
                        continue;
                    }
                }
                service.delete(over, &name).await.map_err(device_error)?;
                tui::success(format!("Deleted device {}", tui::accent(&name)));
            }
            Ok(())
        }
    }
}

/// What `rmra device ls --with-...` adds.
#[derive(Clone, Copy)]
struct Extras {
    status: bool,
    version: bool,
}

/// A device's status and version, each when asked for; an error is the
/// reason it could not be read.
#[derive(Default)]
struct Extra {
    status: Option<std::result::Result<DeviceStatus, String>>,
    version: Option<std::result::Result<ImageVersion, String>>,
}

/// How many devices are read at once.
const EXTRAS_CONCURRENCY: usize = 16;

/// The status and version of `names`, read a few devices at a time; one
/// that cannot be read leaves its cell to say so, not the listing.
async fn extras(
    service: &DeviceService,
    monitor: &MonitorService,
    over: Option<&ContextOverride>,
    bucket: &str,
    names: Vec<String>,
    with: Extras,
) -> HashMap<String, Extra> {
    use futures_util::StreamExt;
    futures_util::stream::iter(names)
        .map(|name| async move {
            let status = async {
                if !with.status {
                    return None;
                }
                Some(
                    service
                        .status(over, &name, false)
                        .await
                        .map_err(|report| report.current_context().to_string()),
                )
            };
            let version = async {
                if !with.version {
                    return None;
                }
                Some(
                    image_version(monitor, over, bucket, &name)
                        .await
                        .map_err(|report| report.current_context().to_string()),
                )
            };
            let (status, version) = futures_util::join!(status, version);
            (name, Extra { status, version })
        })
        .buffer_unordered(EXTRAS_CONCURRENCY)
        .collect()
        .await
}

fn status_json(status: &DeviceStatus) -> serde_json::Value {
    json!({
        "connected": status.connected,
        "source": status.source.as_str(),
        "updatedAt": status.updated_at.map(tui::timestamp_utc),
        "stale": status.stale,
        "sessions": status.sessions.iter().map(|session| json!({
            "session": session.session,
            "certificate": session.certificate,
            "openedAt": session.opened_at.map(tui::timestamp_utc),
            "lastHeard": session.last_heard.map(tui::timestamp_utc),
            "channelsOpen": session.channels_open,
            "draining": session.draining,
        })).collect::<Vec<_>>(),
    })
}

/// A status in a listing: one word, and how old the news is when the
/// device is not connected.
fn status_cell(status: &std::result::Result<DeviceStatus, String>) -> (String, Option<tui::Tone>) {
    let Ok(status) = status else {
        return ("?".to_owned(), Some(tui::Tone::Idle));
    };
    let since = |word: &str| match status.updated_at {
        Some(at) => format!("{word}, {}", tui::ago(at)),
        None => word.to_owned(),
    };
    if status.connected {
        ("connected".to_owned(), Some(tui::Tone::Good))
    } else if status.stale {
        (since("stale"), Some(tui::Tone::Warn))
    } else if status.updated_at.is_none() {
        ("never connected".to_owned(), Some(tui::Tone::Idle))
    } else {
        (since("offline"), Some(tui::Tone::Idle))
    }
}

/// The image `name` runs, from its latest `system` document.
async fn image_version(
    monitor: &MonitorService,
    over: Option<&ContextOverride>,
    bucket: &str,
    name: &str,
) -> Result<ImageVersion> {
    let system = monitor
        .document(over, bucket, name, SYSTEM)
        .await
        .map_err(monitor_error)?;
    ImageVersion::of(&system).ok_or_else(|| Report::new(Error::NoVersion(name.to_owned())))
}

fn version_json(version: &ImageVersion) -> serde_json::Value {
    json!({
        "version": version.version,
        "semver": version.semver,
        "machine": version.machine,
        "buildDate": version.build_date,
        "slot": version.slot,
        "reportedAt": tui::timestamp_utc(version.reported_at),
    })
}

/// `rmra device status`'s table: the connection, how recent the answer
/// is, the version, then a line per session.
fn status_lines(
    status: &DeviceStatus,
    version: &std::result::Result<ImageVersion, String>,
) -> Vec<String> {
    let mut lines = Vec::new();
    let connected = if status.connected {
        tui::toned("connected", tui::Tone::Good)
    } else if status.stale {
        tui::toned("not connected (no news in time)", tui::Tone::Warn)
    } else {
        tui::toned("not connected", tui::Tone::Idle)
    };
    lines.push(format!("status        {connected}"));
    lines.push(format!(
        "as of         {}",
        match (status.source, status.updated_at) {
            (remora_device::model::StatusSource::Live, _) => "now (asked live)".to_owned(),
            (_, Some(at)) => format!(
                "{} ({}) {}",
                tui::timestamp(at),
                tui::ago(at),
                tui::dim("-- --live to ask now")
            ),
            (_, None) => tui::dim("never connected"),
        }
    ));
    lines.push(format!(
        "version       {}",
        match version {
            Ok(version) => {
                let mut text = version.version.clone();
                if let Some(semver) = version.semver.as_deref().filter(|s| *s != text) {
                    text.push_str(&format!(" ({semver})"));
                }
                format!(
                    "{text} {}",
                    tui::dim(format!("reported {}", tui::ago(version.reported_at)))
                )
            }
            Err(why) => tui::dim(format!("unknown: {why}")),
        }
    ));
    for (index, session) in status.sessions.iter().enumerate() {
        let label = if index == 0 { "session" } else { "" };
        let mut parts = vec![session.session.clone()];
        if let Some(opened) = session.opened_at {
            parts.push(format!("opened {}", tui::timestamp(opened)));
        }
        if let Some(heard) = session.last_heard {
            parts.push(format!("last heard {}", tui::ago(heard)));
        }
        parts.push(match session.channels_open {
            1 => "1 channel open".to_owned(),
            count => format!("{count} channels open"),
        });
        if session.draining {
            parts.push(tui::toned("draining", tui::Tone::Warn));
        }
        lines.push(format!("{label:<13} {}", parts.join(", ")));
    }
    lines
}

/// A line of `rmra device ls`: a device (and when it was manufactured,
/// when its factory record says), or a factory record with no device.
enum Row {
    Device {
        device: Device,
        created_at: Option<SystemTime>,
    },
    Factory(FactoryDevice),
}

impl Row {
    fn name(&self) -> &str {
        match self {
            Row::Device { device, .. } => &device.name,
            Row::Factory(device) => &device.name,
        }
    }

    /// When it was manufactured, when known.
    fn created_at(&self) -> Option<SystemTime> {
        match self {
            Row::Device { created_at, .. } => *created_at,
            Row::Factory(device) => device.created_at,
        }
    }

    /// `enrolled`, `createdAt` and `owner` only with --with-factory-devices.
    fn json(&self, with_factory_devices: bool) -> serde_json::Value {
        match (self, with_factory_devices) {
            (Row::Device { device: d, .. }, false) => json!({
                "name": d.name,
                "labels": d.labels,
                "enrolledAt": d.enrolled_at.map(tui::timestamp_utc),
            }),
            (
                Row::Device {
                    device: d,
                    created_at,
                },
                true,
            ) => json!({
                "name": d.name,
                "labels": d.labels,
                "enrolled": true,
                "createdAt": created_at.map(tui::timestamp_utc),
                "enrolledAt": d.enrolled_at.map(tui::timestamp_utc),
            }),
            (Row::Factory(d), _) => json!({
                "name": d.name,
                "labels": null,
                "enrolled": false,
                "owner": d.owner,
                "createdAt": d.created_at.map(tui::timestamp_utc),
                "enrolledAt": null,
            }),
        }
    }
}

/// Both listings merged, oldest manufactured first; `manufactured` dates
/// the devices. Undated ones come first (made before the platform kept the
/// date), then by name -- all of them, without --with-factory-devices.
fn rows(
    devices: Vec<Device>,
    factory: Vec<FactoryDevice>,
    manufactured: &HashMap<String, SystemTime>,
) -> Vec<Row> {
    let mut rows: Vec<_> = devices
        .into_iter()
        .map(|device| Row::Device {
            created_at: manufactured.get(&device.name).copied(),
            device,
        })
        .chain(factory.into_iter().map(Row::Factory))
        .collect();
    rows.sort_by(|a, b| (a.created_at(), a.name()).cmp(&(b.created_at(), b.name())));
    rows
}

/// A date in a table: empty where the platform has none (not applicable,
/// or older than the platform keeping it).
pub(crate) fn time_cell(time: Option<SystemTime>) -> String {
    time.map(tui::timestamp).unwrap_or_default()
}

/// Where a device without an operational record stands.
pub(crate) fn factory_state(device: &FactoryDevice) -> (&'static str, tui::Tone) {
    match device.owner {
        Some(_) => ("not enrolled", tui::Tone::Warn),
        None => ("in stock", tui::Tone::Idle),
    }
}

pub(crate) fn labels_line<'a>(
    labels: impl IntoIterator<Item = (&'a String, &'a String)>,
) -> String {
    labels
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(crate) fn print_json(value: &serde_json::Value) {
    println!(
        "{}",
        serde_json::to_string_pretty(value).expect("json values serialize")
    );
}
