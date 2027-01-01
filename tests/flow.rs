//! Every command through the binary against pk-cli-drive's fake Drive server
//! on 127.0.0.1, with synthetic files only. No keychain (the vault's key is
//! in a test file), no Google.

mod support;

use pk_cli_drive::google::fake::{DownloadFault, When, ACCOUNT, MY_DRIVE, ROOT_ID};
use serde_json::Value;
use support::{md5_hex, s, Env, PROFILE};

fn store() -> String {
    format!("gdrive:{PROFILE}/{ROOT_ID}")
}

fn at(rel: &str) -> String {
    format!("{}/{rel}", store())
}

fn paths(v: &Value) -> Vec<String> {
    v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["path"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn sign_in_status_about_folders_and_logout() {
    let e = Env::with_fake();
    let login = e.login(&[]);
    assert_eq!(login["schema"], "auth-login/v1");
    assert_eq!(login["username"], ACCOUNT);
    assert_eq!(
        login["scopes"],
        serde_json::json!(["drive"]),
        "full drive by default"
    );
    let status = e.ok(&["status", "--profile", PROFILE]);
    assert_eq!(status["schema"], "auth-status/v1");
    assert_eq!(status["authenticated"], true);
    assert_eq!(status["session_valid"], true);
    let auth = e.ok(&["auth", "status", "--profile", PROFILE]);
    assert_eq!(auth["authenticated"], true);
    let about = e.ok(&["about", "--profile", PROFILE]);
    assert_eq!(about["schema"], "drive-about/v1");
    assert_eq!(about["account"], ACCOUNT);
    let made = e.ok(&["folder", "create", "Scratch", "--profile", PROFILE]);
    assert_eq!(made["existing"], false);
    let spec = made["spec"].as_str().unwrap().to_string();
    assert!(spec.starts_with("gdrive:home/"), "{spec}");
    let again = e.ok(&["folder", "create", "Scratch", "--profile", PROFILE]);
    assert_eq!(again["existing"], true);
    let folders = e.ok(&["folder", "list", "--profile", PROFILE]);
    assert!(folders.to_string().contains("Scratch"), "{folders}");
    let listed = e.ok(&["profiles", "list"]);
    assert!(listed.to_string().contains(ACCOUNT), "{listed}");
    // The new folder is a store gdrv can write to.
    e.write("one.txt", b"one");
    e.ok(&["cp", s(&e.path("one.txt")), &format!("{spec}/")]);
    assert_eq!(paths(&e.ok(&["ls", &spec])), vec!["one.txt"]);
    let out = e.ok(&["logout", "--profile", PROFILE]);
    assert_eq!(out["signed_out"], true);
    let status = e.ok(&["status", "--profile", PROFILE, "--local"]);
    assert_eq!(status["authenticated"], false);
}

#[test]
fn a_client_imported_alone_then_a_scope_asked_for() {
    let e = Env::with_fake();
    let imported = e
        .cmd()
        .args([
            "--json",
            "client",
            "import",
            "--profile",
            PROFILE,
            "--stdin",
        ])
        .write_stdin(pk_cli_drive::google::fake::CLIENT_JSON)
        .output()
        .unwrap();
    assert!(
        imported.status.success(),
        "{}",
        String::from_utf8_lossy(&imported.stderr)
    );
    let login = e.login(&["--scope", "file"]);
    assert_eq!(login["scopes"], serde_json::json!(["drive.file"]));
}

#[test]
fn ls_one_level_recursive_one_file_and_listings() {
    let e = Env::signed_in();
    let f = e.fake();
    let sub = f.add_folder(ROOT_ID, "sub");
    f.add_file(ROOT_ID, "a.txt", b"aaa");
    f.add_file(&sub, "b.txt", b"bb");
    f.add_google_doc(ROOT_ID, "notes");
    let shared = f.add_file(MY_DRIVE, "elsewhere.pdf", b"%PDF-shared");
    f.add_shortcut(ROOT_ID, "link.pdf", &shared);

    let one = e.ok(&["ls", &store()]);
    assert_eq!(one["schema"], "drive-entry-list/v1");
    assert_eq!(one["listing"], "whole");
    assert_eq!(paths(&one), vec!["a.txt", "link.pdf", "notes", "sub"]);
    let items = one["items"].as_array().unwrap();
    let a = &items[0];
    assert_eq!(a["type"], "file");
    assert_eq!(a["size"], 3);
    assert_eq!(a["md5"], md5_hex(b"aaa"));
    assert!(a["modified"].as_str().unwrap().ends_with('Z'));
    assert_eq!(
        items[1]["md5"],
        md5_hex(b"%PDF-shared"),
        "a shortcut is its target"
    );
    assert_eq!(items[2]["type"], "document");
    assert!(items[2].get("md5").is_none());
    assert_eq!(items[3]["type"], "folder");
    // The folder each item is in, for every row, a followed shortcut's too.
    assert!(items.iter().all(|i| i["parent"] == ROOT_ID), "{one}");

    let bytes = e.ok(&["ls", "--listing", "bytes", &store()]);
    assert_eq!(paths(&bytes), vec!["a.txt", "sub"]);

    let deep = e.ok(&["ls", "-R", &store()]);
    assert_eq!(
        paths(&deep),
        vec!["a.txt", "link.pdf", "notes", "sub/b.txt"]
    );
    assert_eq!(paths(&e.ok(&["ls", "-R", &at("sub")])), vec!["b.txt"]);
    let file = e.ok(&["ls", &at("sub/b.txt")]);
    assert_eq!(paths(&file), vec!["b.txt"]);
    assert_eq!(file["items"][0]["size"], 2);

    let err = e.fails(4, &["ls", &at("nothing")]);
    assert_eq!(err["code"], "not_found");
    let err = e.fails(4, &["ls", "gdrive:home/0BnoSuchFolderAtAll"]);
    assert_eq!(err["code"], "not_found");

    // Text mode: a table, folders with a trailing `/`.
    let out = e.run(&["ls", &store()]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("sub/"), "{text}");
    assert!(text.contains(&md5_hex(b"aaa")), "{text}");
}

#[test]
fn root_is_my_drive() {
    let e = Env::signed_in();
    e.fake().add_file(MY_DRIVE, "top.txt", b"top");
    let root = format!("gdrive:{PROFILE}/root");
    let listed = e.ok(&["ls", &root]);
    assert_eq!(listed["location"], root);
    assert_eq!(paths(&listed), vec!["Store", "top.txt"]);
    e.write("up/deep/x.txt", b"x");
    e.ok(&["cp", s(&e.path("up")), &format!("{root}/scratch")]);
    assert_eq!(
        paths(&e.ok(&["ls", "-R", &root])),
        vec!["scratch/deep/x.txt", "top.txt"]
    );
    let back = e.path("back");
    let down = e.ok(&["cp", &format!("{root}/scratch"), s(&back)]);
    assert_eq!(down["copied"], 1);
    assert_eq!(std::fs::read(back.join("deep/x.txt")).unwrap(), b"x");
    assert_eq!(
        paths(&e.ok(&["md5sum", &root])),
        vec!["scratch/deep/x.txt", "top.txt"]
    );
    e.ok(&[
        "mv",
        &format!("{root}/top.txt"),
        &format!("{root}/scratch/"),
    ]);
    assert_eq!(e.fake().children(MY_DRIVE, "top.txt").len(), 0);
    e.ok(&["rm", "--force", &format!("{root}/scratch/top.txt")]);
}

#[test]
fn cat_prints_bytes_and_refuses_what_has_none() {
    let e = Env::signed_in();
    let f = e.fake();
    f.add_file(ROOT_ID, "hello.txt", b"hello\n");
    f.add_file(ROOT_ID, "blob.bin", &[0xff, 0xfe, 0x00, 0x01]);
    f.add_google_doc(ROOT_ID, "sheet");
    f.add_folder(ROOT_ID, "dir");
    let out = e.run(&["cat", &at("hello.txt")]);
    assert!(out.status.success());
    assert_eq!(out.stdout, b"hello\n");
    let bin = e.run(&["cat", &at("blob.bin")]);
    assert_eq!(bin.stdout, [0xff, 0xfe, 0x00, 0x01]);
    let doc = e.ok(&["cat", &at("hello.txt")]);
    assert_eq!(doc["schema"], "drive-file/v1");
    assert_eq!(doc["encoding"], "utf-8");
    assert_eq!(doc["content"], "hello\n");
    assert_eq!(doc["md5"], md5_hex(b"hello\n"));
    let doc = e.ok(&["cat", &at("blob.bin")]);
    assert_eq!(doc["encoding"], "base64");
    assert_eq!(doc["content"], "//4AAQ==");
    let err = e.fails(2, &["cat", &at("sheet")]);
    assert_eq!(err["reason"], "google_document");
    assert_eq!(e.fails(2, &["cat", &at("dir")])["code"], "usage");
    assert_eq!(
        e.fails(4, &["cat", &at("missing.txt")])["code"],
        "not_found"
    );
}

#[test]
fn cp_a_file_up_and_down_compares_md5_and_refuses_other_bytes_without_force() {
    let e = Env::signed_in();
    let local = e.write("report.txt", b"v1");
    let up = e.ok(&["cp", s(&local), &at("inbox/")]);
    assert_eq!(up["schema"], "drive-copy/v1");
    assert_eq!(up["direction"], "upload");
    assert_eq!(up["copied"], 1);
    assert_eq!(up["bytes"], 2);
    assert_eq!(up["destination"], at("inbox/report.txt"));
    assert_eq!(e.fake().content("inbox/report.txt").unwrap(), b"v1");
    let id = e.fake().find("inbox/report.txt").unwrap();
    let same = e.ok(&["cp", s(&local), &at("inbox/report.txt")]);
    assert_eq!(
        (same["copied"].as_u64(), same["unchanged"].as_u64()),
        (Some(0), Some(1))
    );
    std::fs::write(&local, b"v2").unwrap();
    let err = e.fails(2, &["cp", s(&local), &at("inbox/report.txt")]);
    assert_eq!(err["reason"], "existing_differs");
    assert!(err["remedy"].as_str().unwrap().contains("--force"), "{err}");
    assert_eq!(e.fake().content("inbox/report.txt").unwrap(), b"v1");
    let forced = e.ok(&["cp", "--force", s(&local), &at("inbox/report.txt")]);
    assert_eq!(forced["replaced"], 1);
    assert_eq!(e.fake().content("inbox/report.txt").unwrap(), b"v2");
    assert_eq!(
        e.fake().find("inbox/report.txt").unwrap(),
        id,
        "replaced in place"
    );
    // Into an existing folder without the trailing slash.
    e.ok(&["cp", s(&local), &at("inbox")]);
    assert_eq!(e.fake().count("inbox", "report.txt"), 1);

    // Down: to a path, into a directory, unchanged, other bytes.
    let down = e.path("down/copy.txt");
    let got = e.ok(&["cp", &at("inbox/report.txt"), s(&down)]);
    assert_eq!(got["direction"], "download");
    assert_eq!(got["copied"], 1);
    assert_eq!(std::fs::read(&down).unwrap(), b"v2");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&down).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "downloads are owner-only");
    }
    let dir = e.path("down");
    e.ok(&["cp", &at("inbox/report.txt"), s(&dir)]);
    assert_eq!(std::fs::read(dir.join("report.txt")).unwrap(), b"v2");
    let same = e.ok(&["cp", &at("inbox/report.txt"), s(&down)]);
    assert_eq!(same["unchanged"], 1);
    std::fs::write(&down, b"local edit").unwrap();
    let err = e.fails(2, &["cp", &at("inbox/report.txt"), s(&down)]);
    assert_eq!(err["reason"], "existing_differs");
    assert_eq!(std::fs::read(&down).unwrap(), b"local edit");
    e.ok(&["cp", "--force", &at("inbox/report.txt"), s(&down)]);
    assert_eq!(std::fs::read(&down).unwrap(), b"v2");

    assert_eq!(
        e.fails(4, &["cp", s(&e.path("nope.txt")), &at("x.txt")])["code"],
        "not_found"
    );
    assert_eq!(
        e.fails(4, &["cp", &at("nope.txt"), s(&e.path("x.txt"))])["code"],
        "not_found"
    );
}

#[test]
fn cp_trees_both_ways_skip_what_matches() {
    let e = Env::signed_in();
    e.write("tree/a.json", b"a");
    e.write("tree/sub/b.json", b"b");
    e.write("tree/sub/c.json", b"c");
    let tree = e.path("tree");
    let up = e.ok(&["cp", s(&tree), &at("copy")]);
    assert_eq!(
        (up["copied"].as_u64(), up["unchanged"].as_u64()),
        (Some(3), Some(0))
    );
    let again = e.ok(&["cp", s(&tree), &at("copy")]);
    assert_eq!(
        (again["copied"].as_u64(), again["unchanged"].as_u64()),
        (Some(0), Some(3))
    );
    std::fs::write(tree.join("sub/c.json"), b"changed").unwrap();
    let err = e.fails(2, &["cp", s(&tree), &at("copy")]);
    assert_eq!(err["reason"], "existing_differs");
    assert!(err["remedy"].as_str().unwrap().contains("--force"));
    let forced = e.ok(&["cp", "--force", s(&tree), &at("copy")]);
    assert_eq!(forced["replaced"], 1);

    e.fake()
        .add_google_doc(&e.fake().find("copy").unwrap(), "plan");
    let back = e.path("back");
    let down = e.ok(&["cp", &at("copy"), s(&back)]);
    assert_eq!(down["copied"], 3);
    assert_eq!(down["skipped_documents"], 1);
    assert_eq!(std::fs::read(back.join("sub/c.json")).unwrap(), b"changed");
    let again = e.ok(&["cp", &at("copy"), s(&back)]);
    assert_eq!(
        (again["copied"].as_u64(), again["unchanged"].as_u64()),
        (Some(0), Some(3))
    );
    std::fs::write(back.join("a.json"), b"mine").unwrap();
    let err = e.fails(2, &["cp", &at("copy"), s(&back)]);
    assert_eq!(err["reason"], "existing_differs");
    let remedy = err["remedy"].as_str().unwrap();
    assert!(
        remedy.contains("--force")
            && remedy.contains("overwritten")
            && !remedy.contains("revision"),
        "a download's remedy is about the local files: {remedy}"
    );
    assert_eq!(std::fs::read(back.join("a.json")).unwrap(), b"mine");
    let forced = e.ok(&["cp", "--force", &at("copy"), s(&back)]);
    assert_eq!(forced["replaced"], 1);
    assert_eq!(std::fs::read(back.join("a.json")).unwrap(), b"a");

    // One file at a time, both ways.
    std::fs::write(tree.join("sub/d.json"), b"d").unwrap();
    let one = e.ok(&["cp", "--transfers", "1", s(&tree), &at("copy")]);
    assert_eq!(
        (one["copied"].as_u64(), one["unchanged"].as_u64()),
        (Some(1), Some(3))
    );
    let one = e.ok(&["cp", "--transfers", "1", &at("copy"), s(&back)]);
    assert_eq!(one["copied"], 1);
    assert_eq!(std::fs::read(back.join("sub/d.json")).unwrap(), b"d");

    // A file in the way of a tree, either side.
    let err = e.fails(2, &["cp", s(&tree), &at("copy/a.json")]);
    assert_eq!(err["code"], "usage");
    let err = e.fails(2, &["cp", &at("copy"), s(&back.join("a.json"))]);
    assert_eq!(err["code"], "usage");
}

#[test]
fn a_download_refuses_names_that_would_leave_the_directory() {
    let e = Env::signed_in();
    let shared = e.fake().add_folder(ROOT_ID, "shared");
    e.fake().add_file(&shared, "fine.txt", b"fine");
    e.fake().add_file(&shared, "..", b"theirs");
    let back = e.path("back");
    let err = e.fails(1, &["cp", &at("shared"), s(&back)]);
    assert_eq!(err["reason"], "unsafe_name", "{err}");
    assert!(!e.root.join("theirs").exists());
}

#[test]
fn writes_do_not_go_through_shortcuts() {
    let e = Env::signed_in();
    let target = e.fake().add_folder(MY_DRIVE, "Theirs");
    e.fake().add_shortcut(ROOT_ID, "linked", &target);
    e.write("x.txt", b"x");
    let err = e.fails(2, &["cp", s(&e.path("x.txt")), &at("linked/")]);
    assert_eq!(err["reason"], "shortcut", "{err}");
    assert_eq!(e.fake().children(&target, "x.txt").len(), 0);
}

#[test]
fn mv_renames_and_moves_and_refuses_to_overwrite_without_force() {
    let e = Env::signed_in();
    let f = e.fake();
    f.add_file(ROOT_ID, "a.txt", b"a");
    f.add_file(ROOT_ID, "b.txt", b"b");
    f.add_folder(ROOT_ID, "done");
    let moved = e.ok(&["mv", &at("a.txt"), &at("done/")]);
    assert_eq!(moved["schema"], "drive-move/v1");
    assert_eq!(moved["to"], at("done/a.txt"));
    assert_eq!(moved["replaced"], false);
    e.ok(&["mv", &at("done/a.txt"), &at("done/renamed.txt")]);
    assert_eq!(f.content("done/renamed.txt").unwrap(), b"a");
    let err = e.fails(2, &["mv", &at("b.txt"), &at("done/renamed.txt")]);
    assert_eq!(err["reason"], "occupied");
    assert!(err["remedy"].as_str().unwrap().contains("--force"), "{err}");
    assert_eq!(f.content("b.txt").unwrap(), b"b");
    let old = f.find("done/renamed.txt").unwrap();
    let forced = e.ok(&["mv", "--force", &at("b.txt"), &at("done/renamed.txt")]);
    assert_eq!(forced["replaced"], true);
    assert_eq!(f.content("done/renamed.txt").unwrap(), b"b");
    assert!(f.is_trashed(&old), "the replaced file went to the trash");
    assert_eq!(
        e.fails(4, &["mv", &at("gone.txt"), &at("x.txt")])["code"],
        "not_found"
    );
    assert_eq!(
        e.fails(2, &["mv", &at("done"), &at("elsewhere")])["code"],
        "usage"
    );
}

#[test]
fn rm_trashes_after_checking_every_address() {
    let e = Env::signed_in();
    let f = e.fake();
    let a = f.add_file(ROOT_ID, "a.txt", b"a");
    let b = f.add_file(ROOT_ID, "b.txt", b"b");
    f.add_folder(ROOT_ID, "dir");
    // A missing one stops the whole removal before anything is trashed.
    let err = e.fails(4, &["rm", "--force", &at("a.txt"), &at("missing.txt")]);
    assert_eq!(err["code"], "not_found");
    assert!(!f.is_trashed(&a));
    assert_eq!(e.fails(2, &["rm", "--force", &at("dir")])["code"], "usage");
    f.clear_requests();
    assert_eq!(
        e.fails(6, &["rm", &at("a.txt")])["code"],
        "confirmation_required"
    );
    assert!(
        f.requests().is_empty(),
        "exit 6 sent nothing: {:?}",
        f.requests()
    );
    let gone = e.ok(&["rm", "--force", &at("a.txt"), &at("b.txt")]);
    assert_eq!(gone["schema"], "drive-trash/v1");
    assert_eq!(gone["trashed"], 2);
    assert!(f.is_trashed(&a) && f.is_trashed(&b));
}

#[test]
fn mkdir_makes_parents_and_keeps_what_is_there() {
    let e = Env::signed_in();
    let made = e.ok(&["mkdir", &at("x/y/z")]);
    assert_eq!(made["schema"], "drive-mkdir/v1");
    assert_eq!(made["created"], true);
    assert!(e.fake().find("x/y/z").is_some());
    assert_eq!(e.ok(&["mkdir", &at("x/y")])["created"], false);
    e.fake().add_file(ROOT_ID, "plain", b"p");
    assert_eq!(e.fails(2, &["mkdir", &at("plain")])["code"], "usage");
}

#[test]
fn md5sum_lists_files_below_or_one_file() {
    let e = Env::signed_in();
    let f = e.fake();
    let sub = f.add_folder(ROOT_ID, "sub");
    f.add_file(&sub, "b.txt", b"bb");
    f.add_file(ROOT_ID, "a.txt", b"aaa");
    f.add_google_doc(ROOT_ID, "notes");
    let all = e.ok(&["md5sum", &store()]);
    assert_eq!(all["schema"], "drive-hash-list/v1");
    assert_eq!(paths(&all), vec!["a.txt", "sub/b.txt"]);
    assert_eq!(paths(&e.ok(&["hashes", &at("sub")])), vec!["b.txt"]);
    let one = e.ok(&["md5sum", &at("a.txt")]);
    assert_eq!(one["items"][0]["md5"], md5_hex(b"aaa"));
    assert_eq!(one["items"][0]["size"], 3);
    let text = String::from_utf8(e.run(&["md5sum", &store()]).stdout).unwrap();
    assert_eq!(
        text,
        format!(
            "{}  a.txt\n{}  sub/b.txt\n",
            md5_hex(b"aaa"),
            md5_hex(b"bb")
        )
    );
    assert_eq!(
        e.fails(2, &["md5sum", &at("notes")])["reason"],
        "google_document"
    );
}

#[test]
fn shared_names_are_listed_with_their_ids_and_refused_in_a_path() {
    let e = Env::signed_in();
    let f = e.fake();
    let one = f.add_file(ROOT_ID, "index.json", b"one");
    let two = f.add_file(ROOT_ID, "index.json", b"two");
    let none = e.ok(&["duplicates", &at("")]);
    assert_eq!(none["schema"], "drive-duplicate-list/v1");
    let groups = none["items"].as_array().unwrap();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0]["name"], "index.json");
    assert_eq!(groups[0]["type"], "file");
    let mut ids = vec![one, two];
    ids.sort();
    assert_eq!(groups[0]["ids"], serde_json::json!(ids));

    // A listing shows both, each with its id, as rclone lists them.
    let listed = e.ok(&["ls", &store()]);
    let rows: Vec<(&str, &str)> = listed["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| (i["path"].as_str().unwrap(), i["id"].as_str().unwrap()))
        .collect();
    assert_eq!(
        rows,
        vec![
            ("index.json", ids[0].as_str()),
            ("index.json", ids[1].as_str())
        ]
    );
    assert_eq!(
        paths(&e.ok(&["md5sum", &store()])),
        vec!["index.json", "index.json"]
    );

    // A path cannot name one of them.
    for args in [
        &["cat", &at("index.json")][..],
        &["ls", &at("index.json")],
        &["md5sum", &at("index.json")],
    ] {
        let err = e.fails(1, args);
        assert_eq!(err["reason"], "duplicate_name", "{args:?}");
        let remedy = err["remedy"].as_str().unwrap();
        assert!(remedy.contains("gdrv duplicates"), "{err}");
        assert!(remedy.contains("by its own id"), "{err}");
    }

    // Other names in the folder are unaffected: a file, a folder, a document.
    f.add_file(ROOT_ID, "other.txt", b"other");
    let sub = f.add_folder(ROOT_ID, "sub");
    f.add_file(&sub, "in.txt", b"in");
    f.add_google_doc(ROOT_ID, "plan");
    assert_eq!(e.run(&["cat", &at("other.txt")]).stdout, b"other");
    assert_eq!(paths(&e.ok(&["ls", &at("sub")])), vec!["in.txt"]);
    assert_eq!(e.ok(&["ls", &at("plan")])["items"][0]["type"], "document");

    // Two folders of one name: both walked; each addressed by its id.
    let d1 = f.add_folder(ROOT_ID, "dir");
    let d2 = f.add_folder(ROOT_ID, "dir");
    f.add_file(&d1, "a.txt", b"a");
    f.add_file(&d2, "b.txt", b"b");
    let deep = paths(&e.ok(&["ls", "-R", &store()]));
    assert!(
        deep.contains(&"dir/a.txt".to_string()) && deep.contains(&"dir/b.txt".to_string()),
        "{deep:?}"
    );
    assert_eq!(e.fails(1, &["ls", &at("dir")])["reason"], "duplicate_name");
    assert_eq!(
        paths(&e.ok(&["ls", &format!("gdrive:{PROFILE}/{d2}")])),
        vec!["b.txt"]
    );
}

#[test]
fn rmdir_trashes_only_empty_folders_after_checking_every_address() {
    let e = Env::signed_in();
    let f = e.fake();
    let empty = f.add_folder(ROOT_ID, "empty");
    let also = f.add_folder(ROOT_ID, "also-empty");
    let full = f.add_folder(ROOT_ID, "full");
    f.add_file(&full, "kept.txt", b"kept");
    let only_docs = f.add_folder(ROOT_ID, "docs");
    f.add_google_doc(&only_docs, "plan");
    let left = f.add_folder(ROOT_ID, "left");
    let old = f.add_file(&left, "old.txt", b"old");
    f.trash(&old);
    f.add_file(ROOT_ID, "plain.txt", b"p");
    let theirs = f.add_folder(MY_DRIVE, "Theirs");
    f.add_shortcut(ROOT_ID, "linked", &theirs);

    // A full folder among the addresses stops the run before anything is trashed.
    let err = e.fails(2, &["rmdir", "--force", &at("empty"), &at("full")]);
    assert_eq!(err["reason"], "not_empty", "{err}");
    assert!(!f.is_trashed(&empty) && !f.is_trashed(&full));
    // A Google document counts as something held.
    assert_eq!(
        e.fails(2, &["rmdir", "--force", &at("docs")])["reason"],
        "not_empty"
    );
    assert_eq!(
        e.fails(2, &["rmdir", "--force", &at("plain.txt")])["code"],
        "usage"
    );
    assert_eq!(
        e.fails(4, &["rmdir", "--force", &at("nothing")])["code"],
        "not_found"
    );
    assert_eq!(
        e.fails(2, &["rmdir", "--force", &at("linked")])["reason"],
        "shortcut"
    );
    assert!(!f.is_trashed(&theirs));
    f.clear_requests();
    assert_eq!(
        e.fails(6, &["rmdir", &at("empty")])["code"],
        "confirmation_required"
    );
    assert!(f.requests().is_empty(), "exit 6 sent nothing");

    let gone = e.ok(&[
        "rmdir",
        "--force",
        &at("empty"),
        &at("also-empty"),
        &at("left"),
    ]);
    assert_eq!(gone["schema"], "drive-rmdir/v1");
    assert_eq!(gone["trashed"], 3);
    assert!(f.is_trashed(&empty) && f.is_trashed(&also) && f.is_trashed(&left));
    assert!(!f.is_trashed(&full));

    // Under root: the scratch folder `folder create` makes is trashed from My Drive.
    let made = e.ok(&["folder", "create", "Scratch", "--profile", PROFILE]);
    let scratch = made["spec"]
        .as_str()
        .unwrap()
        .rsplit('/')
        .next()
        .unwrap()
        .to_string();
    e.ok(&[
        "rmdir",
        "--force",
        &format!("gdrive:{PROFILE}/root/Scratch"),
    ]);
    assert!(f.is_trashed(&scratch));
}

#[test]
fn a_trash_that_fails_partway_names_what_is_already_in_the_trash() {
    let e = Env::signed_in();
    let f = e.fake();
    let refuse = |id: &str| {
        f.fail_next(
            &format!("PATCH /drive/v3/files/{id}"),
            403,
            "insufficientFilePermissions",
            1,
            When::Before,
        )
    };

    let one = f.add_file(ROOT_ID, "one.txt", b"1");
    let two = f.add_file(ROOT_ID, "two.txt", b"2");
    refuse(&two);
    let err = e.fails(3, &["rm", "--force", &at("one.txt"), &at("two.txt")]);
    let remedy = err["remedy"].as_str().unwrap_or_default();
    assert!(
        remedy.contains("already trashed: ") && remedy.contains("one.txt"),
        "{err}"
    );
    assert!(!remedy.contains("two.txt"), "{err}");
    assert!(f.is_trashed(&one) && !f.is_trashed(&two));

    let d1 = f.add_folder(ROOT_ID, "d1");
    let d2 = f.add_folder(ROOT_ID, "d2");
    refuse(&d2);
    let err = e.fails(3, &["rmdir", "--force", &at("d1"), &at("d2")]);
    let remedy = err["remedy"].as_str().unwrap_or_default();
    assert!(
        remedy.contains("already trashed: ") && remedy.contains("d1"),
        "{err}"
    );
    assert!(f.is_trashed(&d1) && !f.is_trashed(&d2));

    // The first item failing leaves the remedy as Drive's error gave it.
    let three = f.add_file(ROOT_ID, "three.txt", b"3");
    refuse(&three);
    let err = e.fails(3, &["rm", "--force", &at("three.txt")]);
    assert!(
        !err["remedy"]
            .as_str()
            .unwrap_or_default()
            .contains("already trashed"),
        "{err}"
    );
}

// ── stat and permissions ────────────────────────────────────────────────

fn grant<'a>(v: &'a Value, email: &str) -> &'a Value {
    v["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["email"] == email)
        .unwrap_or_else(|| panic!("no grant for {email}: {v}"))
}

#[test]
fn stat_names_one_items_parent_and_what_is_known_of_it() {
    let e = Env::signed_in();
    let f = e.fake();
    let a = f.add_folder(ROOT_ID, "a");
    let b = f.add_folder(&a, "b");
    let file = f.add_file(&b, "f.txt", b"hello");

    let v = e.ok(&["stat", &at("a/b")]);
    assert_eq!(v["schema"], "drive-item/v1");
    assert_eq!(
        (&v["id"], &v["parent"], &v["type"]),
        (
            &Value::from(b.as_str()),
            &Value::from(a.as_str()),
            &Value::from("folder")
        )
    );
    assert_eq!(v["can_share"], true);
    assert_eq!(v["owned_by_me"], true);
    assert!(v.get("md5").is_none() && v.get("trashed").is_none(), "{v}");
    let v = e.ok(&["stat", &at("a/b/f.txt")]);
    assert_eq!(v["parent"], b.as_str());
    assert_eq!(
        (&v["size"], &v["md5"]),
        (&Value::from(5), &Value::from(md5_hex(b"hello")))
    );
    // By its own id, with no folder named.
    let by_id = e.ok(&["stat", &format!("gdrive:{PROFILE}/{file}")]);
    assert_eq!(
        (&by_id["id"], &by_id["parent"]),
        (&Value::from(file.as_str()), &Value::from(b.as_str()))
    );
    // `ls` names it too.
    let listed = e.ok(&["ls", &at("a/b")]);
    assert_eq!(listed["items"][0]["parent"], b.as_str());
    // My Drive has no parent, and a hidden one is left out, not guessed.
    let root = e.ok(&["stat", &format!("gdrive:{PROFILE}/root")]);
    assert!(root.get("parent").is_none(), "{root}");
    f.hide_parent(&file);
    assert!(e.ok(&["stat", &at("a/b/f.txt")]).get("parent").is_none());

    assert_eq!(e.fails(4, &["stat", &at("nothing")])["code"], "not_found");
    let err = e.fails(4, &["stat", "gdrive:home/1NoSuchItem"]);
    assert!(
        err["remedy"].as_str().unwrap().contains("check the id"),
        "{err}"
    );
    // Human output is key: value lines.
    let out = e.run(&["stat", &at("a/b")]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("parent: "), "{text}");
}

#[test]
fn permissions_list_shows_who_may_open_an_item_and_where_each_grant_comes_from() {
    let e = Env::signed_in();
    let f = e.fake();
    let a = f.add_folder(ROOT_ID, "a");
    let file = f.add_file(&a, "f.txt", b"x");
    f.share(&a, "user", "reader", "above@example.test");
    f.share(&file, "user", "writer", "direct@example.test");
    f.share(&file, "domain", "reader", "example.test");
    f.share(&file, "anyone", "reader", "");
    f.clear_requests();
    let v = e.ok(&["permissions", "list", &at("a/f.txt")]);
    assert_eq!(v["schema"], "drive-permission-list/v1");
    assert_eq!(
        (&v["id"], &v["parent"]),
        (&Value::from(file.as_str()), &Value::from(a.as_str()))
    );
    assert_eq!(v["can_share"], true);
    assert_eq!(grant(&v, ACCOUNT)["source"], "direct");
    let above = grant(&v, "above@example.test");
    assert_eq!(
        (&above["source"], &above["role"], &above["inherited_from"]),
        (
            &Value::from("inherited"),
            &Value::from("reader"),
            &Value::from(a.as_str())
        )
    );
    assert_eq!(grant(&v, "direct@example.test")["source"], "direct");
    let links = v["link_sharing"].as_array().unwrap();
    assert_eq!(links.len(), 2, "{v}");
    assert!(
        links
            .iter()
            .any(|l| l["type"] == "domain" && l["domain"] == "example.test"),
        "{v}"
    );
    assert!(
        links
            .iter()
            .any(|l| l["type"] == "anyone" && l["discoverable"] == false),
        "{v}"
    );
    // Nothing but reads were sent.
    assert!(
        f.requests().iter().all(|r| r.starts_with("GET ")),
        "{:?}",
        f.requests()
    );

    let out = e.run(&["permissions", "list", &at("a/f.txt")]);
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(
        text.contains("anyone with the link") && text.contains("above@example.test"),
        "{text}"
    );
    assert!(!text.contains("null"), "{text}");

    // A folder by its id, and one whose parent this sign-in cannot read.
    let v = e.ok(&["permissions", "list", &format!("gdrive:{PROFILE}/{a}")]);
    assert_eq!(grant(&v, "above@example.test")["source"], "direct");
    f.unlistable(&a);
    let v = e.ok(&["permissions", "list", &at("a/f.txt")]);
    assert_eq!(grant(&v, "above@example.test")["source"], "unknown");

    // An item whose grants Drive will not list says so, with a remedy.
    let theirs = f.add_file(ROOT_ID, "theirs.txt", b"t");
    f.owned_by_another(&theirs);
    f.unlistable(&theirs);
    let err = e.fails(3, &["permissions", "list", &at("theirs.txt")]);
    assert_eq!(err["reason"], "permissions_hidden");
    assert!(err["remedy"].as_str().unwrap().contains("owner"), "{err}");
    assert_eq!(
        e.fails(4, &["permissions", "list", &at("none")])["code"],
        "not_found"
    );
}

#[test]
fn a_limited_folder_says_so_and_grants_on_it_are_direct() {
    let e = Env::signed_in();
    let f = e.fake();
    let a = f.add_folder(ROOT_ID, "a");
    f.share(&a, "user", "reader", "above@example.test");
    let locked = f.add_folder(&a, "locked");
    f.limit_access(&locked);
    f.share(&locked, "user", "writer", "inside@example.test");
    f.view_only(&locked, "above@example.test");
    let v = e.ok(&["permissions", "list", &at("a/locked")]);
    assert_eq!(v["limited_access"], true);
    assert_eq!(grant(&v, "inside@example.test")["source"], "direct");
    let view = grant(&v, "above@example.test");
    assert_eq!(
        (&view["view"], &view["source"]),
        (&Value::from("metadata"), &Value::from("inherited"))
    );
}

#[test]
fn a_google_document_is_exported_by_cat_and_cp() {
    let e = Env::signed_in();
    let f = e.fake();
    let docs = f.add_folder(ROOT_ID, "docs");
    let doc = f.add_google(&docs, "Notes", "document", "synthetic text\n");
    f.add_google(&docs, "Sums", "spreadsheet", "1,2\n");
    f.add_file(&docs, "a.txt", b"bytes");

    // cat: the text on stdout, a note on stderr that nothing was checked.
    let out = e.run(&["cat", "--export", "md", &at("docs/Notes")]);
    assert!(out.status.success());
    assert_eq!(out.stdout, b"exported as text/markdown\nsynthetic text\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains("no md5"));
    let quiet = e.run(&["-q", "cat", "--export", "md", &at("docs/Notes")]);
    assert!(
        quiet.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&quiet.stderr)
    );
    // By the document's own id, as JSON.
    let v = e.ok(&["cat", "--export", "txt", &format!("gdrive:{PROFILE}/{doc}")]);
    assert_eq!(v["schema"], "drive-file/v1");
    assert_eq!(v["content"], "exported as text/plain\nsynthetic text\n");
    assert_eq!(v["export"]["format"], "txt");
    assert_eq!(v["export"]["md5_checked"], false);
    assert!(v.get("md5").is_none(), "{v}");

    // cp into a directory: the format's extension, owner-only.
    let dir = e.path("out");
    std::fs::create_dir(&dir).unwrap();
    let v = e.ok(&[
        "cp",
        "--export",
        "md",
        &at("docs/Notes"),
        &format!("{}/", s(&dir)),
    ]);
    let written = dir.join("Notes.md");
    assert_eq!(v["destination"], s(&written));
    assert_eq!(
        (v["copied"].as_u64(), v["export"]["md5_checked"].as_bool()),
        (Some(1), Some(false))
    );
    assert_eq!(
        std::fs::read(&written).unwrap(),
        b"exported as text/markdown\nsynthetic text\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(&written).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }
    // Again: the same bytes, unchanged. Other bytes there need --force.
    let v = e.ok(&["cp", "--export", "md", &at("docs/Notes"), s(&dir)]);
    assert_eq!(v["unchanged"], 1);
    std::fs::write(&written, b"edited").unwrap();
    let err = e.fails(2, &["cp", "--export", "md", &at("docs/Notes"), s(&dir)]);
    assert_eq!(err["reason"], "existing_differs");
    let v = e.ok(&[
        "cp",
        "--force",
        "--export",
        "md",
        &at("docs/Notes"),
        s(&dir),
    ]);
    assert_eq!(v["replaced"], 1);
    // A named file takes the name as given.
    let named = e.path("named.csv");
    e.ok(&["cp", "--export", "csv", &at("docs/Sums"), s(&named)]);
    assert_eq!(
        std::fs::read(&named).unwrap(),
        b"exported as text/csv\n1,2\n"
    );

    // Refusals: a format the document lacks, a file with bytes, a folder,
    // an upload, a word that is no format.
    let err = e.fails(2, &["cat", "--export", "md", &at("docs/Sums")]);
    assert_eq!(err["reason"], "export_format");
    assert!(
        err["remedy"].as_str().unwrap().contains("xlsx, csv"),
        "{err}"
    );
    for rel in ["docs/a.txt", "docs"] {
        let err = e.fails(2, &["cat", "--export", "txt", &at(rel)]);
        assert_eq!(err["reason"], "not_exportable", "{rel}");
    }
    let up = e.write("up.txt", b"x");
    e.fails(2, &["cp", "--export", "txt", s(&up), &at("docs/")]);
    let out = e.run(&["cat", "--export", "markdown", &at("docs/Notes")]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(
        e.fails(4, &["cat", "--export", "txt", &at("docs/none")])["code"],
        "not_found"
    );
}

#[test]
fn a_file_is_read_copied_and_trashed_by_its_own_id() {
    let e = Env::signed_in();
    let f = e.fake();
    let one = f.add_file(ROOT_ID, "same.md", b"first");
    let two = f.add_file(ROOT_ID, "same.md", b"second");
    let id = |x: &str| format!("gdrive:{PROFILE}/{x}");
    // The path names two files and is refused; each id names one.
    assert_eq!(
        e.fails(1, &["cat", &at("same.md")])["reason"],
        "duplicate_name"
    );
    let out = e.run(&["cat", &id(&two)]);
    assert_eq!(out.stdout, b"second");
    let v = e.ok(&["cat", &id(&one)]);
    assert_eq!(
        (v["content"].as_str(), v["md5"].is_string()),
        (Some("first"), true)
    );

    let dir = e.path("got");
    std::fs::create_dir(&dir).unwrap();
    let v = e.ok(&["cp", &id(&two), s(&dir)]);
    assert_eq!(v["copied"], 1);
    assert_eq!(std::fs::read(dir.join("same.md")).unwrap(), b"second");
    assert_eq!(e.ok(&["cp", &id(&two), s(&dir)])["unchanged"], 1);

    let v = e.ok(&["rm", "--force", &id(&one)]);
    assert_eq!(v["trashed"], 1);
    assert!(f.is_trashed(&one) && !f.is_trashed(&two));
    // The name is one file's again; the trashed id is gone.
    assert_eq!(e.run(&["cat", &at("same.md")]).stdout, b"second");
    e.fails(4, &["rm", "--force", &id(&one)]);
    // A folder's id is not a file.
    let dir_id = f.add_folder(ROOT_ID, "kept");
    e.fails(2, &["rm", "--force", &id(&dir_id)]);
    assert!(!f.is_trashed(&dir_id));
}

#[test]
fn an_id_or_an_export_that_is_refused_touches_nothing() {
    let e = Env::signed_in();
    let f = e.fake();
    let id = |x: &str| format!("gdrive:{PROFILE}/{x}");
    let dir = f.add_folder(ROOT_ID, "kept");
    let doc = f.add_google(ROOT_ID, "Notes", "document", "x\n");
    let out = e.path("out");
    std::fs::create_dir(&out).unwrap();

    // By id: a folder is not read, a document has no bytes to read.
    e.fails(2, &["cat", &id(&dir)]);
    assert_eq!(e.fails(2, &["cat", &id(&doc)])["reason"], "google_document");
    assert_eq!(
        e.fails(2, &["cp", &id(&doc), s(&out)])["reason"],
        "google_document"
    );
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
    // rm by id trashes a Google document, as rm by path does.
    assert_eq!(e.ok(&["rm", "--force", &id(&doc)])["trashed"], 1);
    assert!(f.is_trashed(&doc));

    // A document named so that it would land outside the directory.
    let big = f.add_google(ROOT_ID, "Big", "document", "x\n");
    let unsafe_id = f.add_google(&dir, "../x", "document", "x\n");
    let err = e.fails(
        1,
        &[
            "cp",
            "--export",
            "txt",
            &id(&unsafe_id),
            &format!("{}/", s(&out)),
        ],
    );
    assert_eq!(err["reason"], "unsafe_name", "{err}");
    // Drive's 10 MB export limit.
    f.too_large_to_export(&big);
    let err = e.fails(1, &["cat", "--export", "txt", &at("Big")]);
    assert_eq!(err["reason"], "export_too_large", "{err}");
    assert_eq!(std::fs::read_dir(&out).unwrap().count(), 0);
}

#[test]
fn cat_prints_the_ranges_asked_for_and_nothing_else() {
    let e = Env::signed_in();
    let f = e.fake();
    let body: Vec<u8> = (0..100_000u32).map(|i| (i % 251) as u8).collect();
    let id = f.add_file(ROOT_ID, "a.zip", &body);
    let by_id = format!("gdrive:{PROFILE}/{id}");

    // The end of the file, by its own id.
    let out = e.run(&["cat", &by_id, "--range", "-22"]);
    assert!(out.status.success(), "{out:?}");
    assert_eq!(out.stdout, body[body.len() - 22..]);
    assert!(out.stderr.is_empty(), "{out:?}");
    // Several, by path, in the order given.
    let out = e.run(&[
        "cat",
        "--range",
        "50-59",
        "--range=0-0",
        &at("a.zip"),
        "--range",
        "99990-",
    ]);
    assert_eq!(
        out.stdout,
        [&body[50..60], &body[..1], &body[99_990..]].concat()
    );

    // Many, from a file and from standard input.
    let spans: Vec<(usize, usize)> = (0..300).map(|i| ((i * 7919) % 99_000, 700 + i)).collect();
    let list: String = spans
        .iter()
        .map(|(at, len)| format!("{at}-{}\n", at + len - 1))
        .collect();
    let want: Vec<u8> = spans
        .iter()
        .flat_map(|(at, len)| body[*at..at + len].to_vec())
        .collect();
    let file = e.write("ranges.txt", format!("\n{list}\n").as_bytes());
    f.clear_requests();
    let out = e.run(&["cat", &by_id, "--ranges-from", s(&file)]);
    assert!(out.status.success(), "{out:?}");
    assert!(out.stdout == want, "the bytes differ");
    assert_eq!(f.ranges_asked().len(), 300);
    let out = e.run_stdin(&["cat", &by_id, "--ranges-from", "-"], list.as_bytes());
    assert!(out.stdout == want, "the bytes differ");
}

#[test]
fn cat_puts_one_small_range_in_a_document_that_says_it_was_not_checked() {
    let e = Env::signed_in();
    let f = e.fake();
    f.add_file(ROOT_ID, "a.txt", b"hello range\n");
    f.add_file(ROOT_ID, "big.bin", &vec![0u8; 16 * 1024 * 1024 + 1]);
    let doc = e.ok(&["cat", &at("a.txt"), "--range", "6-10"]);
    assert_eq!(
        doc,
        serde_json::json!({
            "schema": "drive-file/v1",
            "location": at("a.txt"),
            "size": 5,
            "range": {"start": 6, "end": 10, "file_size": 12, "md5_checked": false},
            "encoding": "utf-8",
            "content": "range",
        })
    );
    f.clear_requests();
    let err = e.fails(
        2,
        &["cat", &at("a.txt"), "--range", "0-1", "--range", "3-4"],
    );
    assert_eq!(err["code"], "usage");
    assert!(f.requests().is_empty());
    let err = e.fails(2, &["cat", &at("big.bin"), "--range", "0-"]);
    assert_eq!(err["code"], "usage");
    assert!(f.ranges_asked().is_empty());
}

#[test]
fn cat_refuses_a_range_the_file_does_not_have_and_one_that_changed() {
    let e = Env::signed_in();
    let f = e.fake();
    let id = f.add_file(ROOT_ID, "a.zip", b"ABCDEFGHIJ");
    f.add_google_doc(ROOT_ID, "sheet");
    f.add_folder(ROOT_ID, "dir");
    let out = e.run(&["cat", &at("a.zip"), "--range", "0-3", "--range", "8-10"]);
    assert_eq!((out.status.code(), out.stdout.len()), (Some(2), 0));
    let err = e.fails(2, &["cat", &at("a.zip"), "--range", "10-"]);
    assert_eq!(err["reason"], "range_beyond_end");
    assert!(f.ranges_asked().is_empty());

    f.next_download(&id, 0, DownloadFault::ReplacedBy(b"abcdefghij".to_vec()));
    let err = e.fails(5, &["cat", &at("a.zip"), "--range", "0-3"]);
    assert_eq!(err["reason"], "file_changed");

    let err = e.fails(2, &["cat", &at("sheet"), "--range", "0-3"]);
    assert_eq!(err["reason"], "google_document");
    let err = e.fails(2, &["cat", &at("dir"), "--range", "0-3"]);
    assert_eq!(err["reason"], "not_a_file");
    e.fails(4, &["cat", &at("none"), "--range", "0-3"]);
}

#[test]
fn owned_lists_by_owner_wherever_an_item_is_biggest_first() {
    let e = Env::signed_in();
    let f = e.fake();
    let a = f.add_folder(MY_DRIVE, "a");
    f.add_file(&a, "big.bin", b"ten bytes!");
    let theirs = f.add_folder(MY_DRIVE, "theirs");
    f.owned_by_another(&theirs);
    f.add_file(&theirs, "mine.bin", b"abcdef");
    let gone = f.add_folder(MY_DRIVE, "gone");
    f.add_file(&gone, "old.bin", b"xyz");
    f.trash(&gone);

    let v = e.ok(&["owned", "--profile", PROFILE]);
    assert_eq!(v["schema"], "drive-owned-list/v1");
    assert_eq!(v["my_drive"], MY_DRIVE);
    let rows: Vec<(&str, &str, u64)> = v["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| {
            (
                i["path"].as_str().unwrap(),
                i["place"].as_str().unwrap(),
                i["quota_bytes"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        rows,
        vec![
            ("a/big.bin", "my_drive", 10),
            (&*format!("[{theirs}]/mine.bin"), "other_folder", 6),
            ("gone/old.bin", "trash", 3),
        ]
    );
    assert_eq!(v["items"][0]["md5"], md5_hex(b"ten bytes!"));
    assert_eq!(v["by_place"]["trash"]["quota_bytes"], 3);
    assert_eq!(v["by_place"]["no_folder"]["items"], 0);
    assert_eq!(v["truncated"], false);

    // Folders on request; the limit and the floor leave the totals alone.
    let v = e.ok(&[
        "owned",
        "--profile",
        PROFILE,
        "--folders",
        "--min-bytes",
        "0",
    ]);
    assert!(paths(&v).contains(&"a".to_string()), "{v}");
    let v = e.ok(&["owned", "--profile", PROFILE, "--limit", "1"]);
    assert_eq!(paths(&v), vec!["a/big.bin"]);
    assert_eq!(v["quota_bytes"], 19);
    assert_eq!(
        (&v["matching"], &v["truncated"]),
        (&Value::from(3), &Value::from(true))
    );
    let v = e.ok(&["owned", "--profile", PROFILE, "--min-bytes", "5"]);
    assert_eq!(paths(&v).len(), 2);

    // A profile is required, as for about.
    assert_eq!(e.run(&["--json", "owned"]).status.code(), Some(2));
}
