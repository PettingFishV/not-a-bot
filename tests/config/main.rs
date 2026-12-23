//! Config, credential and cache paths, driven through the real binary.

use httpmock::prelude::*;
use std::path::Path;
use std::process::{Command, Output};

/// Run `nab` with only the given variables set.
fn nab(args: &[&str], envs: &[(&str, &str)]) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_nab"));
    for (key, _) in std::env::vars() {
        if key.starts_with("NOT_A_BOT_") || key == "XDG_CONFIG_HOME" {
            cmd.env_remove(key);
        }
    }
    cmd.args(args)
        .envs(envs.iter().copied())
        .output()
        .expect("run nab")
}

fn write_deepl_key(dir: &Path, value: &str) {
    std::fs::create_dir_all(dir).unwrap();
    let body = format!("[deepl.default]\napi_key = \"{value}\"\n");
    std::fs::write(dir.join("credentials.toml"), body).unwrap();
}

fn configured(envs: &[(&str, &str)]) -> bool {
    let out = nab(&["keys"], envs);
    String::from_utf8_lossy(&out.stdout).contains("deepl")
}

#[test]
fn credentials_follow_the_base_directory() {
    let home = tempfile::tempdir().unwrap();
    write_deepl_key(home.path(), "k");
    assert!(configured(&[(
        "NOT_A_BOT_HOME",
        home.path().to_str().unwrap()
    )]));

    let xdg = tempfile::tempdir().unwrap();
    write_deepl_key(&xdg.path().join("not-a-bot"), "k");
    assert!(configured(&[(
        "XDG_CONFIG_HOME",
        xdg.path().to_str().unwrap()
    )]));
}

#[test]
fn missing_keyring_entry_names_the_provider_account() {
    let home = tempfile::tempdir().unwrap();
    write_deepl_key(home.path(), "@keyring");
    let creds = home.path().join("credentials.toml");
    let out = nab(
        &["keys"],
        &[
            ("NOT_A_BOT_HOME", home.path().to_str().unwrap()),
            ("NOT_A_BOT_CREDENTIALS", creds.to_str().unwrap()),
        ],
    );
    assert_eq!(out.status.code(), Some(2));
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("deepl.api_key"), "{err}");
}

#[test]
fn azure_region_is_read_from_the_environment() {
    let server = MockServer::start();
    let mock = server.mock(|when, then| {
        when.method(POST)
            .path("/translate")
            .header("Ocp-Apim-Subscription-Region", "eastasia");
        then.status(200).json_body(
            serde_json::json!([{"translations": [{"text": "ni hao", "to": "zh-Hans"}]}]),
        );
    });
    let home = tempfile::tempdir().unwrap();
    let config = format!("[provider.azure]\nbase_url = \"{}\"\n", server.base_url());
    std::fs::write(home.path().join("config.toml"), config).unwrap();
    let out = nab(
        &["translate", "hello", "-s", "en", "-t", "zh", "-p", "azure"],
        &[
            ("NOT_A_BOT_HOME", home.path().to_str().unwrap()),
            ("NOT_A_BOT_AZURE_API_KEY", "k"),
            ("NOT_A_BOT_AZURE_REGION", "eastasia"),
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    mock.assert();
}

#[test]
fn keys_reset_reports_a_state_file_it_cannot_remove() {
    let home = tempfile::tempdir().unwrap();
    let envs = [("NOT_A_BOT_HOME", home.path().to_str().unwrap())];
    // No state yet: nothing to clear is not a failure.
    assert!(nab(&["keys", "deepl", "--reset"], &envs).status.success());

    // A directory in the file's place cannot be removed as a file.
    std::fs::create_dir_all(home.path().join("cache/keys-deepl.json")).unwrap();
    let out = nab(&["keys", "deepl", "--reset"], &envs);
    assert!(!out.status.success());
    assert!(!String::from_utf8_lossy(&out.stderr).contains("cooldowns cleared"));
}
