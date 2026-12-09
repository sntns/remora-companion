//! `rmra device list`, `show`, `label`, `status`, `version` and `rm` against the in-process fake remora gateway.

use std::process::Stdio;

use remora_platform_http::test_gateway::TestGateway;

#[tokio::test]
async fn lists_devices_with_their_labels() {
    let (gateway, resolved) = TestGateway::serve().await;
    gateway
        .0
        .lock()
        .unwrap()
        .device_created_at
        .insert("DEV1".into(), "2026-11-02T08:15:00Z".into());
    let config = tempfile::tempdir().unwrap();
    let dir = config.path().join("contexts/test");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("meta.json"),
        format!(
            r#"{{"name":"test","endpoint":{{"address":"{}","tls":{{"disabled":true}}}}}}"#,
            resolved.context.endpoint.address
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("credentials.json"),
        r#"{"kind":"access-key","token":"t"}"#,
    )
    .unwrap();

    let run = |args: &'static [&'static str]| {
        let config = config.path().to_path_buf();
        async move {
            let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_rmra"))
                .args(args)
                .env("RMRA_CONFIG", config)
                // Tables show local time; JSON stays UTC.
                .env("TZ", "Europe/Paris")
                .env_remove("RMRA_CONTEXT")
                .stdin(Stdio::null())
                .output()
                .await
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        }
    };

    let table = run(&["device", "list"]).await;
    let lines: Vec<_> = table.lines().map(str::trim_end).collect();
    assert_eq!(
        lines[0].split_whitespace().collect::<Vec<_>>(),
        ["NAME", "LABELS", "ENROLLED"]
    );
    assert!(
        lines.contains(&"DEV1     board=rp5   2026-11-02 09:15:00"),
        "{table}"
    );
    // Created before the platform kept it: no date.
    assert!(lines.contains(&"DEV3     board=hdc"), "{table}");
    assert_eq!(lines.len(), 5, "{table}");

    assert_eq!(
        run(&["device", "ls", "-q", "--label", "board=hdc"]).await,
        "DEV3\n"
    );

    let json: serde_json::Value = serde_json::from_str(
        &run(&["device", "ls", "--format", "json", "--label", "board=rp5"]).await,
    )
    .unwrap();
    assert_eq!(json.as_array().unwrap().len(), 3);
    assert_eq!(json[1]["name"], "DEV1");
    assert_eq!(json[1]["labels"]["board"], "rp5");
    assert_eq!(json[1]["enrolledAt"], "2026-11-02 08:15:00Z");
    assert_eq!(json[2]["enrolledAt"], serde_json::Value::Null);
}

#[tokio::test]
async fn removes_a_device() {
    let (gateway, resolved) = TestGateway::serve().await;
    let config = tempfile::tempdir().unwrap();
    let dir = config.path().join("contexts/test");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("meta.json"),
        format!(
            r#"{{"name":"test","endpoint":{{"address":"{}","tls":{{"disabled":true}}}}}}"#,
            resolved.context.endpoint.address
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("credentials.json"),
        r#"{"kind":"access-key","token":"t"}"#,
    )
    .unwrap();

    let run = |args: &'static [&'static str]| {
        let config = config.path().to_path_buf();
        async move {
            tokio::process::Command::new(env!("CARGO_BIN_EXE_rmra"))
                .args(args)
                .env("RMRA_CONFIG", config)
                // Tables show local time; JSON stays UTC.
                .env("TZ", "Europe/Paris")
                .env_remove("RMRA_CONTEXT")
                .stdin(Stdio::null())
                .output()
                .await
                .unwrap()
        }
    };

    // Not a terminal: no confirmation asked.
    let output = run(&["device", "rm", "DEV3"]).await;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!gateway.0.lock().unwrap().devices.contains_key("DEV3"));

    let output = run(&["device", "rm", "--force", "DEV3"]).await;
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("no device \"DEV3\""), "{stderr}");
}

#[tokio::test]
async fn lists_factory_devices_with_and_without_their_device() {
    let (gateway, resolved) = TestGateway::serve().await;
    {
        let mut state = gateway.0.lock().unwrap();
        // DEV3 is enrolled; NEW1 was sold and waits, NEW2 is in stock.
        for serial in ["DEV3", "NEW1", "NEW2"] {
            state.factory_devices.insert(serial.into(), 1);
        }
        state.factory_owners.insert("NEW1".into(), "acme".into());
        state
            .factory_created_at
            .insert("DEV3".into(), "2026-10-01T10:00:00Z".into());
        state
            .factory_created_at
            .insert("NEW1".into(), "2026-11-20T14:30:00Z".into());
        state
            .device_created_at
            .insert("DEV3".into(), "2026-10-15T09:00:00Z".into());
    }
    let config = tempfile::tempdir().unwrap();
    let dir = config.path().join("contexts/test");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("meta.json"),
        format!(
            r#"{{"name":"test","endpoint":{{"address":"{}","tls":{{"disabled":true}}}}}}"#,
            resolved.context.endpoint.address
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("credentials.json"),
        r#"{"kind":"access-key","token":"t"}"#,
    )
    .unwrap();

    let run = |args: &'static [&'static str]| {
        let config = config.path().to_path_buf();
        async move {
            let output = tokio::process::Command::new(env!("CARGO_BIN_EXE_rmra"))
                .args(args)
                .env("RMRA_CONFIG", config)
                // Tables show local time; JSON stays UTC.
                .env("TZ", "Europe/Paris")
                .env_remove("RMRA_CONTEXT")
                .stdin(Stdio::null())
                .output()
                .await
                .unwrap();
            assert!(
                output.status.success(),
                "{}",
                String::from_utf8_lossy(&output.stderr)
            );
            String::from_utf8(output.stdout).unwrap()
        }
    };

    // Oldest manufactured first: the undated ones (by name), DEV3 made in
    // October, NEW1 in November.
    assert_eq!(
        run(&["device", "ls", "-q", "--with-factory-devices"]).await,
        "BROKEN\nDEV1\nDEV2\nNEW2\nDEV3\nNEW1\n"
    );
    let table = run(&["device", "ls", "--with-factory-devices"]).await;
    let lines: Vec<_> = table.lines().map(str::trim_end).collect();
    assert_eq!(
        lines[0].split_whitespace().collect::<Vec<_>>(),
        ["NAME", "LABELS", "STATE", "CREATED", "ENROLLED"]
    );
    let words = |name: &str| -> Vec<String> {
        let line = lines.iter().find(|l| l.starts_with(name)).unwrap();
        line.split_whitespace().map(str::to_owned).collect()
    };
    assert_eq!(
        words("DEV3"),
        [
            "DEV3",
            "board=hdc",
            "enrolled",
            "2026-10-01",
            "12:00:00",
            "2026-10-15",
            "11:00:00"
        ]
    );
    assert_eq!(
        words("NEW1"),
        ["NEW1", "not", "enrolled", "2026-11-20", "15:30:00"]
    );
    // Made before the platform kept the date.
    assert_eq!(words("NEW2"), ["NEW2", "in", "stock"]);
    let json: serde_json::Value = serde_json::from_str(
        &run(&["device", "ls", "--format", "json", "--with-factory-devices"]).await,
    )
    .unwrap();
    assert_eq!(json.as_array().unwrap().len(), 6);
    assert_eq!(json[4]["name"], "DEV3");
    assert_eq!(json[4]["enrolled"], true);
    assert_eq!(json[4]["createdAt"], "2026-10-01 10:00:00Z");
    assert_eq!(json[4]["enrolledAt"], "2026-10-15 09:00:00Z");
    assert_eq!(json[5]["createdAt"], "2026-11-20 14:30:00Z");
    assert_eq!(json[5]["name"], "NEW1");
    assert_eq!(json[5]["enrolled"], false);
    assert_eq!(json[5]["owner"], "urn:sntns:iam:test:acme:account");
    // Without the flag, the listing is what it was.
    let json: serde_json::Value =
        serde_json::from_str(&run(&["device", "ls", "--format", "json"]).await).unwrap();
    assert_eq!(json.as_array().unwrap().len(), 4);
    assert!(json[0].get("enrolled").is_none());

    assert_eq!(
        run(&["factory-device", "ls", "-q"]).await,
        "NEW2\nDEV3\nNEW1\n"
    );
    assert_eq!(
        run(&["factory-device", "ls", "-q", "--without-device"]).await,
        "NEW2\nNEW1\n"
    );
    let shown: serde_json::Value =
        serde_json::from_str(&run(&["factory-device", "show", "NEW1", "--format", "json"]).await)
            .unwrap();
    assert_eq!(shown["owner"], "urn:sntns:iam:test:acme:account");
    assert_eq!(shown["certificate"], "urn:test:certificate-NEW1-1");
    assert_eq!(shown["createdAt"], "2026-11-20 14:30:00Z");
    let listed: serde_json::Value =
        serde_json::from_str(&run(&["factory-device", "ls", "--format", "json"]).await).unwrap();
    assert_eq!(listed[0]["createdAt"], serde_json::Value::Null);
    assert_eq!(listed[1]["createdAt"], "2026-10-01 10:00:00Z");

    // Not a terminal: no confirmation asked.
    run(&["factory-device", "rm", "NEW2"]).await;
    assert!(!gateway
        .0
        .lock()
        .unwrap()
        .factory_devices
        .contains_key("NEW2"));
    assert_eq!(
        run(&["factory-device", "ls", "-q", "--without-device"]).await,
        "NEW1\n"
    );
}

/// rmra logged in to `gateway`, in a config of its own.
fn configured(address: &str) -> tempfile::TempDir {
    let config = tempfile::tempdir().unwrap();
    let dir = config.path().join("contexts/test");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("meta.json"),
        format!(
            r#"{{"name":"test","endpoint":{{"address":"{address}","tls":{{"disabled":true}}}}}}"#
        ),
    )
    .unwrap();
    std::fs::write(
        dir.join("credentials.json"),
        r#"{"kind":"access-key","token":"t"}"#,
    )
    .unwrap();
    config
}

async fn rmra(config: &std::path::Path, args: &[&str]) -> std::process::Output {
    tokio::process::Command::new(env!("CARGO_BIN_EXE_rmra"))
        .args(args)
        .env("RMRA_CONFIG", config)
        .env("TZ", "Europe/Paris")
        .env_remove("RMRA_CONTEXT")
        .stdin(Stdio::null())
        .output()
        .await
        .unwrap()
}

fn json_of(output: std::process::Output) -> serde_json::Value {
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

#[tokio::test]
async fn shows_a_device_and_labels_it() {
    let (gateway, resolved) = TestGateway::serve().await;
    {
        let mut state = gateway.0.lock().unwrap();
        state
            .device_created_at
            .insert("DEV1".into(), "2026-11-02T08:15:00Z".into());
        state.device_certificates.insert(
            "DEV1".into(),
            vec!["urn:test:cert-a".into(), "urn:test:cert-b".into()],
        );
    }
    let config = configured(&resolved.context.endpoint.address);
    let config = config.path();

    let shown = json_of(rmra(config, &["device", "show", "DEV1", "--format", "json"]).await);
    assert_eq!(shown["name"], "DEV1");
    assert_eq!(shown["labels"], serde_json::json!({"board": "rp5"}));
    assert_eq!(shown["enrolledAt"], "2026-11-02 08:15:00Z");
    assert_eq!(
        shown["certificates"],
        serde_json::json!(["urn:test:cert-a", "urn:test:cert-b"])
    );

    // Set two, change none, remove one: the others stay.
    let labelled = rmra(
        config,
        &["device", "label", "DEV1", "site=lyon", "room=hall"],
    )
    .await;
    assert!(labelled.status.success(), "{labelled:?}");
    let labelled = rmra(config, &["device", "label", "DEV1", "--unset", "room"]).await;
    assert!(labelled.status.success(), "{labelled:?}");
    let shown = json_of(rmra(config, &["device", "show", "DEV1", "--format", "json"]).await);
    assert_eq!(
        shown["labels"],
        serde_json::json!({"board": "rp5", "site": "lyon"})
    );
    // The new label selects it.
    let listed = rmra(config, &["device", "ls", "-q", "--label", "site=lyon"]).await;
    assert_eq!(String::from_utf8(listed.stdout).unwrap(), "DEV1\n");

    // Refused before reaching the platform: nothing to do, a bad pair.
    for args in [
        &["device", "label", "DEV1"][..],
        &["device", "label", "DEV1", "site"][..],
    ] {
        let refused = rmra(config, args).await;
        assert!(!refused.status.success(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains("invalid labels"),
            "{refused:?}"
        );
    }

    for args in [
        &["device", "show", "NOPE"][..],
        &["device", "label", "NOPE", "a=b"][..],
    ] {
        let missing = rmra(config, args).await;
        assert!(!missing.status.success(), "{args:?}");
        assert!(
            String::from_utf8_lossy(&missing.stderr).contains("no device \"NOPE\" in this account"),
            "{missing:?}"
        );
    }
}

const SYSTEM: &str = "sntns:catalog:test:acme:schema:remora-monitoring-system-v1";

/// DEV1's `system` document, reporting the image it runs.
fn report_version(gateway: &TestGateway) {
    gateway.store_point(
        "remora-device",
        "sntns:remora:test:acme:device:DEV1",
        SYSTEM,
        "2026-12-09T10:00:02Z",
        serde_json::json!({
            "captured-at": "2026-12-09T10:00:00Z",
            "clock-synced": true,
            "document": {
                "cpu": {"count": 4},
                "boot": {
                    "slot": "b",
                    "version": "player-2026.12.08-g490eaa7",
                    "semver": "1.3.0",
                    "machine": "f3apl",
                    "build-date": "2026-12-08T17:00:00Z",
                },
            },
        }),
    );
}

#[tokio::test]
async fn reads_a_device_s_version_from_what_it_reports() {
    let (gateway, resolved) = TestGateway::serve().await;
    report_version(&gateway);
    let config = configured(&resolved.context.endpoint.address);
    let config = config.path();

    let text = rmra(config, &["device", "version", "DEV1"]).await;
    assert!(text.status.success(), "{text:?}");
    assert_eq!(
        String::from_utf8(text.stdout).unwrap(),
        "player-2026.12.08-g490eaa7\n"
    );

    let json = json_of(rmra(config, &["device", "version", "DEV1", "--format", "json"]).await);
    assert_eq!(json["semver"], "1.3.0");
    assert_eq!(json["machine"], "f3apl");
    assert_eq!(json["slot"], "b");
    assert_eq!(json["reportedAt"], "2026-12-09 10:00:00Z");

    // Nothing reported: said so, not an empty line.
    let missing = rmra(config, &["device", "version", "DEV2"]).await;
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("no monitoring data for device \"DEV2\""),
        "{missing:?}"
    );
}

#[tokio::test]
async fn tells_whether_a_device_is_connected() {
    let (gateway, resolved) = TestGateway::serve().await;
    report_version(&gateway);
    gateway.0.lock().unwrap().device_connections.insert(
        "DEV1".into(),
        remora_platform_http::model::DeviceConnection {
            connected: true,
            sessions: vec![remora_platform_http::model::DeviceConnectionSession {
                session: "s-1".into(),
                certificate: "urn:test:cert-a".into(),
                opened_at: Some("2026-12-09T09:00:00Z".into()),
                last_heard: Some("2026-12-09T10:01:00Z".into()),
                channels_open: 2,
                draining: false,
            }],
            updated_at: Some("2026-12-09T10:01:30Z".into()),
            ..Default::default()
        },
    );
    let config = configured(&resolved.context.endpoint.address);
    let config = config.path();

    let shown = json_of(rmra(config, &["device", "status", "DEV1", "--format", "json"]).await);
    assert_eq!(shown["connected"], true);
    assert_eq!(shown["source"], "shadow");
    assert_eq!(shown["updatedAt"], "2026-12-09 10:01:30Z");
    assert_eq!(shown["sessions"][0]["session"], "s-1");
    assert_eq!(shown["sessions"][0]["channelsOpen"], 2);
    assert_eq!(shown["sessions"][0]["openedAt"], "2026-12-09 09:00:00Z");
    assert_eq!(shown["version"]["version"], "player-2026.12.08-g490eaa7");

    let live = json_of(
        rmra(
            config,
            &["device", "status", "DEV1", "--live", "--format", "json"],
        )
        .await,
    );
    assert_eq!(live["source"], "live");
    assert_eq!(live["updatedAt"], serde_json::Value::Null);

    let table = rmra(config, &["device", "status", "DEV1"]).await;
    assert!(table.status.success(), "{table:?}");
    let table = String::from_utf8_lossy(&table.stdout).into_owned()
        + &String::from_utf8_lossy(&table.stderr);
    assert!(table.contains("connected"), "{table}");
    assert!(
        table.contains("player-2026.12.08-g490eaa7 (1.3.0)"),
        "{table}"
    );
    assert!(table.contains("s-1"), "{table}");

    // Never connected, never reported: a status all the same, no version.
    let never = json_of(rmra(config, &["device", "status", "DEV2", "--format", "json"]).await);
    assert_eq!(never["connected"], false);
    assert_eq!(never["sessions"], serde_json::json!([]));
    assert_eq!(never["version"], serde_json::Value::Null);

    let missing = rmra(config, &["device", "status", "NOPE"]).await;
    assert!(!missing.status.success());
    assert!(
        String::from_utf8_lossy(&missing.stderr).contains("no device \"NOPE\" in this account"),
        "{missing:?}"
    );

    // An account without the connection shadow: only --live answers.
    gateway.0.lock().unwrap().no_connection_shadow = true;
    let refused = rmra(config, &["device", "status", "DEV1"]).await;
    assert!(!refused.status.success());
    assert!(
        String::from_utf8_lossy(&refused.stderr).contains("--live"),
        "{refused:?}"
    );
    let live = json_of(
        rmra(
            config,
            &["device", "status", "DEV1", "--live", "--format", "json"],
        )
        .await,
    );
    assert_eq!(live["connected"], true);
}

#[tokio::test]
async fn lists_devices_with_their_status_and_version() {
    let (gateway, resolved) = TestGateway::serve().await;
    report_version(&gateway);
    {
        let mut state = gateway.0.lock().unwrap();
        state.device_connections.insert(
            "DEV1".into(),
            remora_platform_http::model::DeviceConnection {
                connected: true,
                updated_at: Some("2026-12-09T10:01:30Z".into()),
                ..Default::default()
            },
        );
        state.device_connections.insert(
            "DEV2".into(),
            remora_platform_http::model::DeviceConnection {
                connected: false,
                updated_at: Some("2026-12-09T08:00:00Z".into()),
                ..Default::default()
            },
        );
    }
    let config = configured(&resolved.context.endpoint.address);
    let config = config.path();

    let listed = rmra(config, &["device", "ls", "--with-all"]).await;
    assert!(listed.status.success(), "{listed:?}");
    let table = String::from_utf8(listed.stdout).unwrap();
    let lines: Vec<_> = table.lines().map(str::trim_end).collect();
    assert_eq!(
        lines[0].split_whitespace().collect::<Vec<_>>(),
        ["NAME", "LABELS", "ENROLLED", "STATUS", "VERSION"]
    );
    let line = |name: &str| {
        lines
            .iter()
            .find(|line| line.starts_with(&format!("{name} ")))
            .unwrap_or_else(|| panic!("no {name} in {table}"))
            .to_string()
    };
    assert!(line("DEV1").contains("connected"), "{table}");
    assert!(
        line("DEV1").ends_with("player-2026.12.08-g490eaa7"),
        "{table}"
    );
    assert!(line("DEV2").contains("offline, "), "{table}");
    // Never connected, never reported a version.
    assert!(line("DEV3").contains("never connected"), "{table}");
    assert!(line("DEV3").ends_with('?'), "{table}");

    // One flag adds one column.
    let listed = rmra(config, &["device", "ls", "--with-version"]).await;
    let table = String::from_utf8(listed.stdout).unwrap();
    assert_eq!(
        table
            .lines()
            .next()
            .unwrap()
            .split_whitespace()
            .collect::<Vec<_>>(),
        ["NAME", "LABELS", "ENROLLED", "VERSION"]
    );

    let json = json_of(rmra(config, &["device", "ls", "--with-all", "--format", "json"]).await);
    let dev = |name: &str| {
        json.as_array()
            .unwrap()
            .iter()
            .find(|device| device["name"] == name)
            .unwrap()
            .clone()
    };
    assert_eq!(dev("DEV1")["status"]["connected"], true);
    assert_eq!(
        dev("DEV1")["version"]["version"],
        "player-2026.12.08-g490eaa7"
    );
    assert_eq!(dev("DEV2")["status"]["connected"], false);
    assert_eq!(dev("DEV2")["version"], serde_json::Value::Null);

    // Names only: nothing to add them to.
    let refused = rmra(config, &["device", "ls", "-q", "--with-status"]).await;
    assert!(!refused.status.success());
}
