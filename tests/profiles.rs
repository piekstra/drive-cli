//! Every command that touches an account names its profile, by `--profile`
//! or by its address, and nothing picks one for it. Run through the binary,
//! against the fake Drive server only.

mod support;

use std::collections::BTreeSet;
use std::path::Path;

use clap::CommandFactory;
use pk_cli_drive::google::fake::{FakeDrive, ACCOUNT, CLIENT_JSON, ROOT_ID};
use serde_json::Value;
use support::{one_document, s, Env, DRIVE_JSON, KEYS, PROFILE, VAULT};

/// The variable 0.3.1 read when `--profile` was missing.
const OLD_VARIABLE: &str = "GDRV_DRIVE_PROFILE";

/// How a command names the profile it acts on.
enum Names {
    /// `--profile`, which must be configured.
    Flag(&'static [&'static str]),
    /// `--profile`, which the command may create.
    FlagMayCreate(&'static [&'static str]),
    /// Its own argument (`profiles remove <NAME>`), or `--profile`.
    Argument,
    /// Its addresses: each list is one way to call it, `{}` the address.
    Address(&'static [&'static [&'static str]]),
    /// It touches no account. The arguments of a run without a profile and
    /// its exit code.
    Exempt(&'static [&'static str], i32),
}

/// Every command gdrv has, and how it names its profile. A new command needs
/// a line here: `every_command_names_its_profile_or_is_exempt` fails without
/// one. Only a command that reads no vault and sends nothing to an account is
/// `Exempt`.
const COMMANDS: &[(&str, Names)] = &[
    ("login", Names::FlagMayCreate(&["--client-stdin"])),
    ("status", Names::Flag(&[])),
    ("logout", Names::Flag(&["--forget"])),
    ("about", Names::Flag(&[])),
    ("owned", Names::Flag(&["--limit", "1"])),
    ("client import", Names::FlagMayCreate(&["--stdin"])),
    ("folder create", Names::Flag(&["Reports"])),
    ("folder list", Names::Flag(&[])),
    ("auth login", Names::FlagMayCreate(&["--client-stdin"])),
    ("auth status", Names::Flag(&["--local"])),
    ("auth logout", Names::Flag(&[])),
    ("auth key", Names::Flag(&["--no-dialog"])),
    ("profiles remove", Names::Argument),
    ("ls", Names::Address(&[&["{}"], &["-R", "{}"]])),
    ("stat", Names::Address(&[&["{}"]])),
    ("permissions list", Names::Address(&[&["{}"]])),
    (
        "cat",
        Names::Address(&[&["{}"], &["--export", "txt", "{}"]]),
    ),
    (
        "cp",
        Names::Address(&[
            &["{}", "./out"],
            &["./in", "{}"],
            &["--export", "txt", "{}", "./out"],
        ]),
    ),
    // Its destination alone too: a source that is fine must not hide it.
    (
        "mv",
        Names::Address(&[&["{}", "{}"], &["gdrive:owner1/root/a", "{}"]]),
    ),
    ("rm", Names::Address(&[&["{}"], &["--force", "{}"]])),
    ("rmdir", Names::Address(&[&["{}"], &["--force", "{}"]])),
    ("mkdir", Names::Address(&[&["{}"]])),
    ("md5sum", Names::Address(&[&["{}"]])),
    ("duplicates", Names::Address(&[&["{}"]])),
    ("profiles list", Names::Exempt(&[], 0)),
    ("config path", Names::Exempt(&[], 0)),
    ("config show", Names::Exempt(&[], 0)),
    // gdrv has no settings, which is what these two say.
    ("config set", Names::Exempt(&["listing", "bytes"], 2)),
    ("config unset", Names::Exempt(&["listing"], 2)),
    // Through a proxy that is not there: exit 5, so it got as far as asking.
    ("self-update", Names::Exempt(&["--check"], 5)),
    ("completions", Names::Exempt(&["bash"], 0)),
    ("info", Names::Exempt(&[], 0)),
];

/// The commands that run something: those with no subcommand of their own.
fn leaves(command: &clap::Command, path: &str, out: &mut BTreeSet<String>) {
    for sub in command.get_subcommands() {
        let at = format!("{path} {}", sub.get_name()).trim().to_string();
        if sub.has_subcommands() {
            leaves(sub, &at, out);
        } else {
            out.insert(at);
        }
    }
}

#[test]
fn every_command_names_its_profile_or_is_exempt() {
    let mut tree = BTreeSet::new();
    leaves(&drive_cli::cli::Cli::command(), "", &mut tree);
    let listed: BTreeSet<String> = COMMANDS.iter().map(|(c, _)| c.to_string()).collect();
    assert_eq!(listed.len(), COMMANDS.len(), "a command is listed twice");
    let missing: Vec<_> = tree.difference(&listed).collect();
    assert!(
        missing.is_empty(),
        "not in COMMANDS, which says how each command names its profile: {missing:?}"
    );
    let gone: Vec<_> = listed.difference(&tree).collect();
    assert!(
        gone.is_empty(),
        "in COMMANDS, but not a gdrv command: {gone:?}"
    );
}

/// Profiles `names`, each signed in, then a vault key that does not read, so
/// a command that reads the key exits 1, and no request logged yet.
fn guarded(names: &[&str]) -> Env {
    let e = Env::with_fake();
    for name in names {
        e.login_as(name, &[]);
    }
    e.write(KEYS, b"not a key file");
    e.fake().clear_requests();
    e
}

/// A run with the variable 0.3.1 read set to a configured profile.
fn with_old_variable(e: &Env, args: &[String]) -> (Option<i32>, Value) {
    let out = e
        .cmd()
        .env(OLD_VARIABLE, "owner1")
        .arg("--json")
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code(),
        one_document(&out)
            .get("error")
            .cloned()
            .unwrap_or(Value::Null),
    )
}

/// `args` must be exit 2 and name every configured profile.
fn refused(e: &Env, names: &[&str], args: &[String]) {
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let err = e.fails(2, &args);
    assert_eq!(err["code"], "usage", "gdrv {args:?}: {err}");
    let message = err["message"].as_str().unwrap();
    assert!(
        message.contains(&format!("configured: {}", names.join(", "))),
        "gdrv {args:?} does not list {names:?}: {err}"
    );
    // The family's `profiles add` and `adopt` are not gdrv commands.
    for command in ["profiles add", "profiles adopt"] {
        assert!(!err.to_string().contains(command), "gdrv {args:?}: {err}");
    }
}

#[test]
fn a_missing_or_unknown_profile_is_exit_2_listing_the_names_before_any_read() {
    // A lone profile is never picked, so one configured profile is refused
    // as two are.
    for names in [&["owner1"][..], &["owner1", "work"]] {
        let e = guarded(names);
        // The guard: a command that does name its profile reaches the key.
        let reads = e.fails(1, &["about", "--profile", "owner1"]);
        assert!(reads.to_string().contains("test key file"), "{reads}");
        for (command, how) in COMMANDS {
            let call = |extra: &[&str], more: &[&str]| -> Vec<String> {
                command
                    .split(' ')
                    .chain(extra.iter().copied())
                    .chain(more.iter().copied())
                    .map(str::to_string)
                    .collect()
            };
            let flag = |extra: &[&str], may_create: bool| {
                refused(&e, names, &call(extra, &[]));
                refused(&e, names, &call(extra, &["--profile", ""]));
                if !may_create {
                    refused(&e, names, &call(extra, &["--profile", "nobody"]));
                }
                let (code, err) = with_old_variable(&e, &call(extra, &[]));
                assert_eq!(code, Some(2), "gdrv {command}: {err}");
                let message = err["message"].as_str().unwrap();
                assert!(
                    message.contains(&format!("configured: {}", names.join(", "))),
                    "gdrv {command}: {err}"
                );
                // `profiles remove` asks for its argument instead.
                assert!(
                    message.contains(OLD_VARIABLE) || matches!(how, Names::Argument),
                    "gdrv {command}: {err}"
                );
            };
            match how {
                Names::Flag(extra) => flag(extra, false),
                Names::FlagMayCreate(extra) => flag(extra, true),
                Names::Argument => {
                    flag(&["--force"], false);
                    refused(&e, names, &call(&["--force", "nobody"], &[]));
                }
                Names::Address(ways) => {
                    for way in *ways {
                        let to = |address: &str| -> Vec<String> {
                            let args: Vec<String> =
                                way.iter().map(|a| a.replace("{}", address)).collect();
                            call(&args.iter().map(String::as_str).collect::<Vec<_>>(), &[])
                        };
                        // Unknown, left out, and no address at all.
                        for address in ["gdrive:nobody/root/a", "gdrive:/root/a"] {
                            refused(&e, names, &to(address));
                            // The old variable names nothing here either.
                            let (code, err) = with_old_variable(&e, &to(address));
                            assert_eq!(code, Some(2), "gdrv {command} {address}: {err}");
                        }
                        if !way.contains(&"--export") || *command != "cp" {
                            refused(&e, names, &to("./local"));
                        }
                        // A flag that is not the address's.
                        let mut args = to("gdrive:owner1/root/a");
                        args.extend(["--profile".into(), "nobody".into()]);
                        let args: Vec<&str> = args.iter().map(String::as_str).collect();
                        e.fails(2, &args);
                    }
                }
                Names::Exempt(..) => {}
            }
        }
        assert_eq!(e.fake().requests(), Vec::<String>::new());
        // Nothing was removed by the refused logouts and removals.
        let left = e.ok(&["profiles", "list"]);
        assert_eq!(left["profiles"].as_array().unwrap().len(), names.len());
    }
}

#[test]
fn exempt_commands_run_without_a_profile() {
    let none = Env::offline();
    let two = guarded(&["owner1", "work"]);
    for e in [&none, &two] {
        for (command, how) in COMMANDS {
            let Names::Exempt(extra, code) = how else {
                continue;
            };
            let out = e
                .cmd()
                .env(OLD_VARIABLE, "nobody")
                .env("HTTPS_PROXY", "http://127.0.0.1:1")
                .args(command.split(' '))
                .args(*extra)
                .output()
                .unwrap();
            let shown = format!(
                "gdrv {command}: {}{}",
                String::from_utf8_lossy(&out.stdout),
                String::from_utf8_lossy(&out.stderr)
            );
            assert_eq!(out.status.code(), Some(*code), "{shown}");
            assert!(!shown.contains(OLD_VARIABLE), "{shown}");
        }
        for args in [&["--help"][..], &["--version"], &["ls", "--help"]] {
            assert!(e.run(args).status.success(), "{args:?}");
        }
    }
    assert_eq!(two.fake().requests(), Vec::<String>::new());
}

#[test]
fn the_old_variable_changes_nothing_once_a_profile_is_named() {
    let e = Env::signed_in();
    e.fake().add_file(ROOT_ID, "a.txt", b"aaa");
    let address = format!("gdrive:{PROFILE}/{ROOT_ID}");
    for args in [
        &["about", "--profile", PROFILE][..],
        &["ls", &address],
        &["ls", &address, "--profile", PROFILE],
    ] {
        let out = e
            .cmd()
            .env(OLD_VARIABLE, "nobody")
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn auth_key_reads_the_key_for_a_configured_profile() {
    let e = Env::signed_in();
    let key = e.ok(&["auth", "key", "--no-dialog", "--profile", PROFILE]);
    assert_eq!(key["schema"], "auth-key/v1");
    assert_eq!(key["read"], true);
    assert_eq!(key["outcome"], "read");
    assert_eq!(key["grant"], "always");
    assert_eq!(key["account"], "vault-key");
    // A key that does not read is still one document, and not exit 2.
    e.write(KEYS, b"not a key file");
    let out = e.run(&["auth", "key", "--json", "--profile", PROFILE]);
    assert_eq!(out.status.code(), Some(1));
    let failed = one_document(&out);
    assert_eq!(failed["schema"], "auth-key/v1");
    assert_eq!(failed["read"], false);
    assert!(failed["error"]["message"].is_string(), "{failed}");
}

/// With the key lost, `auth key` names the same commands as every other one.
#[test]
fn auth_key_gives_the_remedy_of_the_other_commands_for_a_lost_key() {
    let e = Env::signed_in();
    e.write(KEYS, b"{}");
    let error = |args: &[&str]| {
        let out = e.run(args);
        assert_eq!(out.status.code(), Some(1));
        one_document(&out)["error"].clone()
    };
    let key = error(&["auth", "key", "--json", "--profile", PROFILE]);
    let about = error(&["about", "--json", "--profile", PROFILE]);
    assert_eq!(key["reason"], "vault_key_unusable");
    assert_eq!(key["reason"], about["reason"]);
    assert_eq!(key["remedy"], about["remedy"]);
    let logout = format!("gdrv logout --profile {PROFILE} --forget");
    assert!(key["remedy"].as_str().unwrap().contains(&logout), "{key}");
}

#[test]
fn two_profiles_never_share_a_sign_in() {
    // Two accounts, each on a server of its own that takes only the token it
    // gave out. `work` signs in twice, so the two tokens differ.
    let (home, work) = (FakeDrive::start(), FakeDrive::start());
    work.sign_in_as("work@example.test");
    home.add_file(ROOT_ID, "a.txt", b"of home");
    let mut e = Env::offline();
    e.fake = Some(home);
    e.login_as("home", &[]);
    let home = e.fake.replace(work).unwrap();
    e.login_as("work", &[]);
    e.login_as("work", &[]);
    assert_ne!(home.access_token(), e.fake().access_token());

    let at = |profile: &str, rel: &str| format!("gdrive:{profile}/{ROOT_ID}/{rel}");
    let listed = e.ok(&["profiles", "list"]);
    assert_eq!(listed["profiles"][0]["account"], ACCOUNT);
    assert_eq!(listed["profiles"][1]["account"], "work@example.test");

    // Between two profiles neither cp nor mv does anything, with either
    // profile in the flag or none.
    home.clear_requests();
    e.fake().clear_requests();
    for command in ["cp", "mv"] {
        for flag in [&[][..], &["--profile", "home"], &["--profile", "work"]] {
            for (from, to) in [("home", "work"), ("work", "home")] {
                let (from, to) = (at(from, "a.txt"), at(to, "a.txt"));
                let mut args = vec![command, &from, &to, "--force"];
                args.extend_from_slice(flag);
                let err = e.fails(2, &args);
                assert_eq!(err["code"], "usage", "{args:?}: {err}");
            }
        }
    }
    assert_eq!(home.requests(), Vec::<String>::new());
    assert_eq!(e.fake().requests(), Vec::<String>::new());

    // Down with one sign-in, up with the other.
    let file = e.path("a.txt");
    let work = e.fake.replace(home).unwrap();
    e.ok(&["cp", &at("home", "a.txt"), s(&file)]);
    // `work`'s sign-in is refused by home's account: it is not home's.
    e.fails(3, &["ls", &format!("gdrive:work/{ROOT_ID}")]);
    let home = e.fake.replace(work).unwrap();
    home.clear_requests();
    e.ok(&["cp", s(&file), &at("work", "b.txt")]);
    e.ok(&["stat", &at("work", "b.txt")]);
    assert_eq!(home.requests(), Vec::<String>::new());
}

/// A profile whose record names another account than its stored sign-in is of:
/// nothing is sent, and signing in to the account meant mends it.
#[test]
fn tokens_of_another_account_than_the_records_send_nothing() {
    let e = Env::signed_in();
    let there = format!("gdrive:{PROFILE}/{ROOT_ID}");
    e.ok(&["ls", &there]);
    let mut record: Value =
        serde_json::from_slice(&std::fs::read(e.path(DRIVE_JSON)).unwrap()).unwrap();
    let account = record["profiles"][PROFILE]["account"].take();
    assert!(account.is_string());
    record["profiles"][PROFILE]["account"] = "another@example.test".into();
    e.write(DRIVE_JSON, record.to_string().as_bytes());
    e.fake().clear_requests();
    for _ in 0..2 {
        assert_eq!(e.fails(3, &["ls", &there])["reason"], "account_mismatch");
    }
    assert_eq!(e.fake().requests(), Vec::<String>::new());

    e.login(&["--account", account.as_str().unwrap()]);
    e.ok(&["ls", &there]);
}

#[test]
fn a_client_from_another_cli_needs_its_profile_named() {
    let e = Env::signed_in();
    // Another family CLI's sign-ins: the same files under its own name.
    copy_dir(&e.path(VAULT), &e.path(".config/othercli/vault"));
    let record = std::fs::read(e.path(DRIVE_JSON)).unwrap();
    e.write("config/othercli/drive.json", &record);
    let import = [
        "client",
        "import",
        "--profile",
        "work",
        "--from-cli",
        "othercli",
    ];
    let err = e.fails(2, &import);
    let message = err["message"].as_str().unwrap();
    assert!(
        message.contains("--cli-profile") && message.contains(": home"),
        "{err}"
    );
    let mut named = import.to_vec();
    named.extend(["--cli-profile", "home"]);
    let done = e.ok(&named);
    assert_eq!(done["profile"], "work");
    assert_eq!(done["cli_profile"], "home");
    assert!(!done.to_string().contains("GOCSPX"));

    // Its key is waited for as long as gdrv's own. A key file nobody writes
    // to stands in for a dialog nobody answers.
    #[cfg(unix)]
    {
        let made = std::process::Command::new("mkfifo")
            .arg(e.path(&format!("othercli-{KEYS}")))
            .status()
            .unwrap();
        assert!(made.success());
        let out = e
            .cmd()
            .env("GDRV_KEYCHAIN_WAIT", "1")
            .arg("--json")
            .args(&named)
            .timeout(std::time::Duration::from_secs(30))
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(3));
        let err = one_document(&out)["error"].clone();
        assert!(
            err["message"].as_str().unwrap().contains("othercli"),
            "{err}"
        );
        assert_eq!(err["reason"], "key_not_read");
    }
}

#[test]
fn profiles_are_made_listed_and_removed() {
    let e = Env::with_fake();
    let made = e.run_stdin(
        &["client", "import", "--profile", "work", "--stdin"],
        CLIENT_JSON.as_bytes(),
    );
    assert!(made.status.success());
    e.login_as("home", &[]);
    let names = |e: &Env| -> Vec<String> {
        e.ok(&["profiles", "list"])["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["name"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&e), ["home", "work"]);
    // Removing asks, and takes the name from either place, not from two.
    e.fails(6, &["profiles", "remove", "work"]);
    e.fails(
        2,
        &["profiles", "remove", "work", "--profile", "home", "--force"],
    );
    e.ok(&["profiles", "remove", "--profile", "work", "--force"]);
    assert_eq!(names(&e), ["home"]);
    // The other profile's sign-in is untouched.
    e.ok(&["about", "--profile", "home"]);
    // The key goes with the last of them.
    let has_key = || {
        let keys = std::fs::read_to_string(e.path(KEYS)).unwrap();
        keys.contains("vault-key")
    };
    assert!(has_key());
    e.ok(&["logout", "--profile", "home", "--forget"]);
    assert!(!has_key());
}

/// What gdrv 0.3.1 wrote (tests/fixtures/gdrv-0.3.1) is read as it is: no new
/// sign-in, and the same file and keychain names.
#[test]
fn a_sign_in_made_by_0_3_1_still_works() {
    // The sign-in gives the fake the tokens the fixture's sign-in got.
    let e = Env::signed_in();
    std::fs::remove_dir_all(e.path(VAULT)).unwrap();
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/gdrv-0.3.1");
    copy_dir(&fixture.join("vault"), &e.path(VAULT));
    let record = std::fs::read(fixture.join("drive.json")).unwrap();
    e.write(DRIVE_JSON, &record);
    let key: String = std::fs::read(fixture.join("key.bin"))
        .unwrap()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let item = serde_json::json!({"format": 1, "key": key}).to_string();
    let keys = serde_json::json!({ "vault-key": item }).to_string();
    e.write(KEYS, keys.as_bytes());
    let files = entries(&e.path(VAULT));
    // So the stored token is renewed, as it is after an hour.
    e.fake().expire_access_token();
    e.fake().clear_requests();

    let status = e.ok(&["status", "--profile", "home"]);
    assert_eq!(status["authenticated"], true, "{status}");
    assert_eq!(status["session_valid"], true, "{status}");
    assert_eq!(status["username"], ACCOUNT);
    e.write("up.txt", b"archived");
    let to = format!("gdrive:home/{ROOT_ID}/up.txt");
    e.ok(&["cp", s(&e.path("up.txt")), &to]);
    assert_eq!(e.ok(&["stat", &to])["size"], 8);
    let key = e.ok(&["auth", "key", "--no-dialog", "--profile", "home"]);
    assert_eq!(key["read"], true);

    // The token was renewed in place, in files of the same names, and the
    // profiles and the key item were not rewritten.
    assert!(
        !e.fake().requests().iter().any(|r| r.contains("/auth")),
        "no new sign-in"
    );
    assert_eq!(entries(&e.path(VAULT)), files);
    assert_eq!(std::fs::read(e.path(DRIVE_JSON)).unwrap(), record);
    assert_eq!(std::fs::read(e.path(KEYS)).unwrap(), keys.as_bytes());
}

/// The vault's entry files: not its lock or its key id.
fn entries(vault: &Path) -> BTreeSet<String> {
    std::fs::read_dir(vault)
        .unwrap()
        .map(|f| f.unwrap().file_name().into_string().unwrap())
        .filter(|name| !name.starts_with('.'))
        .collect()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for f in std::fs::read_dir(from).unwrap() {
        let f = f.unwrap();
        std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
    }
}
