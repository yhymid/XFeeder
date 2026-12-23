//! Access tokens of games that Steam hides: `xfeeder steam-tokens`.
//!
//! Of some games (Deadlock) Steam shows builds and branches only to those
//! who ask with the game's access token, a number that Steam gives to the
//! owners. It is the same for all of them and says nothing about who asks.
//! SteamDB gets it from people who run its SteamTokenDumper; here it comes
//! from where that program finds it, too: the files in which the Steam client
//! keeps what it knows about games. With it in `SteamPics.Tokens` the worker
//! asks anonymously, on another machine and without the account.
//!
//! The files, as `SteamTokenDumper` and `SteamAppInfo` of SteamDB's xPaw read
//! them: `appcache/appinfo.vdf` (versions 38 to 41), or since the client of
//! December 2026 `appcache/appinfo/appinfo_XX.vdf` (version 42).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const USAGE: &str = "Usage: xfeeder steam-tokens [APPID]... [--steam DIR] [--config PATH]

Prints the access tokens of games that Steam hides, for Settings.SteamPics.Tokens.
Run it where the Steam client of an account that has the games is installed.
Without an APPID: the steampics:// games of the config.";

/// Where Steam's client keeps its files: installed, Flatpak, Snap.
const FOLDERS: [&str; 5] = [
    ".local/share/Steam",
    ".steam/steam",
    ".steam/root",
    ".var/app/com.valvesoftware.Steam/.local/share/Steam",
    "snap/steam/common/.local/share/Steam",
];

fn number(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

fn long(data: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(data.get(at..at + 8)?.try_into().ok()?))
}

/// The apps in one of the client's files with their tokens (0 = none is
/// needed). `None` when it is not such a file, or not whole.
fn read(data: &[u8]) -> Option<Vec<(u32, u64)>> {
    let magic = number(data, 0)?;
    let version = magic & 0xff;
    if magic >> 8 != 0x07_5644 || !(38..=42).contains(&version) {
        return None;
    }
    let mut out = Vec::new();
    if version == 42 {
        // A header of eleven numbers; then for each app its number, where its
        // info is, and the size of what follows: change, date, token …
        let (apps, size) = (number(data, 16)?, number(data, 20)?);
        let end = 44usize.checked_add(size as usize)?;
        let index = data.get(..end)?;
        let mut at = 44;
        for _ in 0..apps {
            let rest = number(index, at + 12)? as usize;
            out.push((number(index, at)?, long(index, at + 24)?));
            at = at.checked_add(16)?.checked_add(rest)?;
        }
        return Some(out);
    }
    // Magic, universe, and since 41 where the names are.
    let mut at = if version >= 41 { 16 } else { 8 };
    loop {
        let app = number(data, at)?;
        if app == 0 {
            return Some(out);
        }
        let size = number(data, at + 4)? as usize;
        // State, date, token.
        out.push((app, long(data, at + 16)?));
        at = at.checked_add(8)?.checked_add(size)?;
    }
}

/// What the client in `folder` knows; `Err` says what is wrong.
fn tokens(folder: &Path) -> Result<BTreeMap<u32, u64>, String> {
    let cache = folder.join("appcache");
    let mut files: Vec<PathBuf> = std::fs::read_dir(cache.join("appinfo"))
        .into_iter()
        .flatten()
        .filter_map(|file| Some(file.ok()?.path()))
        .filter(|file| {
            let name = file.file_name().unwrap_or_default().to_string_lossy();
            name.starts_with("appinfo_") && name.ends_with(".vdf")
        })
        .collect();
    if files.is_empty() {
        files.push(cache.join("appinfo.vdf"));
    }
    let mut out = BTreeMap::new();
    for file in files {
        let data = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
        let apps = read(&data)
            .ok_or_else(|| format!("{}: not a file this version can read", file.display()))?;
        out.extend(apps);
    }
    Ok(out)
}

pub fn run(args: &[String]) -> ExitCode {
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        crate::out!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    let mut wanted = BTreeSet::new();
    let mut folder = None;
    let mut config = PathBuf::from("./config.json");
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        match (arg.as_str(), arg.parse::<u32>()) {
            ("--steam", _) => folder = args.next().map(PathBuf::from),
            ("--config", _) => config = args.next().map_or(config, PathBuf::from),
            (_, Ok(app)) if app > 0 => {
                wanted.insert(app);
            }
            _ => {
                crate::err!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    if wanted.is_empty() {
        let text = std::fs::read_to_string(&config).unwrap_or_default();
        let root = serde_json::from_str(&text).unwrap_or_default();
        wanted = crate::steam_pics::configured(&root);
    }
    if wanted.is_empty() {
        crate::err!("{} has no steampics:// game.\n\n{USAGE}", config.display());
        return ExitCode::from(2);
    }
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let folder = folder.or_else(|| {
        let folders = FOLDERS.iter().map(|folder| home.join(folder));
        folders.into_iter().find(|f| f.join("appcache").is_dir())
    });
    let Some(folder) = folder else {
        crate::err!("No Steam client found here; name its folder with --steam DIR.");
        return ExitCode::FAILURE;
    };
    let known = match tokens(&folder) {
        Ok(known) => known,
        Err(problem) => {
            crate::err!("{problem}");
            return ExitCode::FAILURE;
        }
    };
    let mut found = Vec::new();
    for app in wanted {
        match known.get(&app) {
            Some(0) => crate::err!("{app}: needs no token"),
            Some(token) => found.push(format!("\"{app}\": \"{token}\"")),
            None => crate::err!("{app}: this Steam client knows nothing about it"),
        }
    }
    if found.is_empty() {
        return ExitCode::FAILURE;
    }
    crate::out!(
        "\"SteamPics\": {{ \"Direct\": true, \"Tokens\": {{ {} }} }}",
        found.join(", ")
    );
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    fn numbers(list: &[u32]) -> Vec<u8> {
        list.iter().flat_map(|n| n.to_le_bytes()).collect()
    }

    /// `appinfo.vdf` as the client wrote it until December 2026.
    fn whole_file(version: u32, apps: &[(u32, u64)]) -> Vec<u8> {
        let mut out = numbers(&[0x0756_4400 | version, 1]);
        if version >= 41 {
            out.extend(9999u64.to_le_bytes());
        }
        for (app, token) in apps {
            let info = b"\x00appinfo\x00\x08\x08";
            let mut entry = numbers(&[2, 1_798_000_000]);
            entry.extend(token.to_le_bytes());
            entry.extend([7; 20]);
            entry.extend(numbers(&[42_600_127]));
            entry.extend([8; 20]);
            entry.extend(info);
            out.extend(numbers(&[*app, entry.len() as u32]));
            out.extend(entry);
        }
        out.extend(numbers(&[0]));
        out
    }

    /// One of the 256 files since then.
    fn shard(apps: &[(u32, u64)]) -> Vec<u8> {
        let mut index = Vec::new();
        for (n, (app, token)) in apps.iter().enumerate() {
            // Of any length: the client keeps more there.
            let more = vec![0; 21 + 4 * n];
            index.extend(numbers(&[*app, 0, 100, 16 + more.len() as u32, 42, 43]));
            index.extend(token.to_le_bytes());
            index.extend(more);
        }
        let mut out = numbers(&[0x0756_442a, 1, 5, 256]);
        out.extend(numbers(&[apps.len() as u32, index.len() as u32]));
        out.extend(numbers(&[0, 0, 100, 0, 0]));
        out.extend(index);
        out.extend([0; 100]);
        out
    }

    #[test]
    fn both_kinds_of_files() {
        let apps = [(730, 0), (1_422_450, u64::MAX - 5), (440, 17)];
        for file in [
            whole_file(40, &apps),
            whole_file(41, &apps),
            shard(&apps),
            shard(&[]),
        ] {
            let read_back = read(&file).unwrap();
            assert!(read_back == apps || read_back.is_empty(), "{read_back:?}");
            // Cut anywhere: no tokens, no panic. (A shard's end is info.)
            for end in 0..file.len().saturating_sub(100) {
                assert!(read(&file[..end]).is_none(), "{end} of {}", file.len());
            }
        }
        assert!(read(b"{\"json\": true} and more of it").is_none());
        assert!(read(&whole_file(43, &apps)).is_none(), "not known yet");
    }

    #[test]
    fn the_client_is_read_in_its_folder() {
        let dir = std::env::temp_dir().join(format!("xf-tokens-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("appcache")).unwrap();
        assert!(tokens(&dir).unwrap_err().contains("appinfo.vdf"));
        std::fs::write(
            dir.join("appcache/appinfo.vdf"),
            whole_file(41, &[(570, 3)]),
        )
        .unwrap();
        assert_eq!(tokens(&dir).unwrap(), BTreeMap::from([(570, 3)]));
        // The client moved to the new files.
        std::fs::create_dir_all(dir.join("appcache/appinfo")).unwrap();
        for (name, apps) in [("00", [(730, 0)]), ("ff", [(1_422_450, 9)])] {
            let file = dir.join(format!("appcache/appinfo/appinfo_{name}.vdf"));
            std::fs::write(file, shard(&apps)).unwrap();
        }
        assert_eq!(
            tokens(&dir).unwrap(),
            BTreeMap::from([(730, 0), (1_422_450, 9)])
        );
        std::fs::write(dir.join("appcache/appinfo/appinfo_01.vdf"), "?").unwrap();
        assert!(tokens(&dir).unwrap_err().contains("appinfo_01.vdf"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
