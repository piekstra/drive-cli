//! `owned`: every item the account owns, wherever it is, by the storage it
//! takes.

use std::collections::HashMap;

use pk_cli_core::{output, CliError};
use pk_cli_drive::google::{DriveCli, DriveSpec, Listing, OwnedFile};
use serde_json::{json, Value};

use crate::cli::OwnedArgs;
use crate::context::open;

/// Where an owned item sits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// In the trash: it still counts against the storage until the trash is
    /// emptied or 30 days pass.
    Trash,
    /// In My Drive, at `path`.
    MyDrive,
    /// In a folder this account does not own (one shared with it, or a
    /// shared drive); `path` starts at that folder's id.
    OtherFolder,
    /// In no folder at all ("orphaned"): Drive's search finds it, no folder
    /// shows it.
    NoFolder,
}

impl Place {
    pub fn as_str(self) -> &'static str {
        match self {
            Place::Trash => "trash",
            Place::MyDrive => "my_drive",
            Place::OtherFolder => "other_folder",
            Place::NoFolder => "no_folder",
        }
    }
}

/// An owned item with its place and path.
#[derive(Debug, Clone)]
pub struct Placed<'a> {
    pub item: &'a OwnedFile,
    pub place: Place,
    /// Folder names from the top of its place down to the item's own name.
    /// Under [`Place::OtherFolder`] the first segment is the id of the
    /// folder of another account, in brackets.
    pub path: String,
}

/// Each item's place and path, from the owned folders among `items`. A
/// trashed item is [`Place::Trash`] whatever its folder; one in a trashed
/// folder is too, as Drive counts it there.
pub fn place<'a>(my_drive: &str, items: &'a [OwnedFile]) -> Vec<Placed<'a>> {
    let by_id: HashMap<&str, &OwnedFile> = items.iter().map(|i| (i.file.id.as_str(), i)).collect();
    items
        .iter()
        .map(|item| {
            let mut names = vec![item.file.name.clone()];
            let mut trashed = item.file.trashed;
            let mut at = item.file.parents.first().map(String::as_str);
            let mut seen = 0;
            let place = loop {
                seen += 1;
                match at {
                    None => break Place::NoFolder,
                    Some(p) if p == my_drive => break Place::MyDrive,
                    // A cycle cannot happen in Drive; the bound keeps a bad
                    // answer from looping.
                    Some(p) if seen > 256 => {
                        names.push(format!("[{p}]"));
                        break Place::OtherFolder;
                    }
                    Some(p) => match by_id.get(p) {
                        Some(folder) => {
                            trashed |= folder.file.trashed;
                            names.push(folder.file.name.clone());
                            at = folder.file.parents.first().map(String::as_str);
                        }
                        None => {
                            names.push(format!("[{p}]"));
                            break Place::OtherFolder;
                        }
                    },
                }
            };
            names.reverse();
            Placed {
                item,
                place: if trashed { Place::Trash } else { place },
                path: names.join("/"),
            }
        })
        .collect()
}

fn kind(item: &OwnedFile) -> &'static str {
    if item.file.is_folder() {
        "folder"
    } else if item.file.is_shortcut() {
        "shortcut"
    } else if item.file.is_blob() {
        "file"
    } else {
        "document"
    }
}

pub fn owned(
    cli: &DriveCli,
    profile: Option<&str>,
    args: &OwnedArgs,
    json: bool,
) -> Result<(), CliError> {
    let name = cli.profile(profile)?;
    cli.require_configured(&name)?;
    let d = open(cli, &DriveSpec::new(name.clone(), "root")?, Listing::Whole)?;
    let owned = d.owned()?;
    let (my_drive, items) = (owned.my_drive, owned.items);
    let mut placed = place(&my_drive, &items);
    placed.sort_by(|a, b| {
        b.item
            .quota_bytes()
            .cmp(&a.item.quota_bytes())
            .then_with(|| a.path.cmp(&b.path))
    });
    let mut totals: HashMap<&str, (u64, u64)> = HashMap::new();
    for p in &placed {
        let t = totals.entry(p.place.as_str()).or_default();
        t.0 += p.item.quota_bytes();
        t.1 += 1;
    }
    let total: u64 = placed.iter().map(|p| p.item.quota_bytes()).sum();
    let chosen: Vec<&Placed> = placed
        .iter()
        .filter(|p| p.item.quota_bytes() >= args.min_bytes)
        .filter(|p| args.folders || !p.item.file.is_folder())
        .collect();
    let matching = chosen.len();
    let rows: Vec<Value> = chosen
        .into_iter()
        .take(args.limit.unwrap_or(usize::MAX))
        .map(|p| {
            let f = &p.item.file;
            let mut row = json!({
                "id": f.id,
                "name": f.name,
                "type": kind(p.item),
                "mime_type": f.mime_type,
                "place": p.place.as_str(),
                "path": p.path,
                "quota_bytes": p.item.quota_bytes(),
            });
            if let Some(size) = f.size() {
                row["size"] = json!(size);
            }
            if let Some(md5) = f.md5() {
                row["md5"] = json!(md5);
            }
            if let Some(parent) = f.parents.first() {
                row["parent"] = json!(parent);
            }
            if let Some(m) = &f.modified_time {
                row["modified"] = json!(m);
            }
            row
        })
        .collect();
    let by_place: serde_json::Map<String, Value> = [
        Place::MyDrive,
        Place::OtherFolder,
        Place::NoFolder,
        Place::Trash,
    ]
    .iter()
    .map(|p| {
        let (bytes, count) = totals.get(p.as_str()).copied().unwrap_or_default();
        (
            p.as_str().to_string(),
            json!({"quota_bytes": bytes, "items": count}),
        )
    })
    .collect();
    let payload = json!({
        "profile": name.as_str(),
        "my_drive": my_drive,
        "quota_bytes": total,
        "by_place": by_place,
        // `items` is a view: --folders and --min-bytes choose the rows that
        // match, --limit cuts them. The totals above count every item.
        "matching": matching,
        "truncated": rows.len() < matching,
        "items": rows,
    });
    output::emit(json, "drive-owned-list", payload, |v| {
        println!("{:>12}  {:>6}  place", "bytes", "items");
        if let Some(places) = v["by_place"].as_object() {
            for (place, t) in places {
                println!(
                    "{:>12}  {:>6}  {place}",
                    t["quota_bytes"].as_u64().unwrap_or(0),
                    t["items"].as_u64().unwrap_or(0)
                );
            }
        }
        println!();
        let rows = v["items"].as_array().map_or(0, Vec::len);
        println!(
            "{rows} of {} matching items listed; the totals above count every item",
            v["matching"].as_u64().unwrap_or(0)
        );
        for row in v["items"].as_array().into_iter().flatten() {
            println!(
                "{:>12}  {:<12}  {}",
                row["quota_bytes"].as_u64().unwrap_or(0),
                row["place"].as_str().unwrap_or(""),
                row["path"].as_str().unwrap_or("")
            );
        }
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, name: &str, parent: Option<&str>, trashed: bool) -> OwnedFile {
        let parents: Vec<&str> = parent.into_iter().collect();
        serde_json::from_value(json!({
            "id": id, "name": name, "mimeType": "application/octet-stream",
            "parents": parents, "trashed": trashed, "quotaBytesUsed": "1",
        }))
        .unwrap()
    }

    #[test]
    fn each_item_gets_its_place_and_path() {
        let items = vec![
            item("top", "Computer", None, false),
            item("f", "a.bin", Some("top"), false),
            item("d", "docs", Some("MY"), false),
            item("g", "b.bin", Some("d"), false),
            item("h", "c.bin", Some("elsewhere"), false),
            item("t", "old", Some("MY"), true),
            item("u", "d.bin", Some("t"), false),
        ];
        let got: Vec<(&str, Place, String)> = place("MY", &items)
            .into_iter()
            .map(|p| (p.item.file.id.as_str(), p.place, p.path))
            .collect();
        assert_eq!(
            got,
            vec![
                ("top", Place::NoFolder, "Computer".into()),
                ("f", Place::NoFolder, "Computer/a.bin".into()),
                ("d", Place::MyDrive, "docs".into()),
                ("g", Place::MyDrive, "docs/b.bin".into()),
                ("h", Place::OtherFolder, "[elsewhere]/c.bin".into()),
                ("t", Place::Trash, "old".into()),
                ("u", Place::Trash, "old/d.bin".into()),
            ]
        );
    }
}
