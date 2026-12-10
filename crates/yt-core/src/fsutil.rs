//! Small helpers for the app's own JSON files: atomic writes (tmp + rename) and tolerant loads.

use anyhow::{Context, Result};
use serde::{de::DeserializeOwned, Serialize};
use std::path::{Path, PathBuf};

/// Writes `bytes` to `path` via a sibling temp file and a rename, so a crash or power cut never
/// leaves a half-written file behind.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    write(path, bytes, false)
}

/// [`write_atomic`] for a file holding sign-in tokens or secrets: readable and writable by the
/// app's own user only (0600 on Unix), also when it is written over in place. Not when the app
/// runs as root (a rooted TV): a firmware update that takes root away leaves the app running as
/// its jail user, which must still read the sign-in root saved.
pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    write(path, bytes, owner_only())
}

/// Private files get mode 0600: on Unix, unless the process runs as root (or it cannot tell).
fn owner_only() -> bool {
    #[cfg(unix)]
    {
        static NOT_ROOT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *NOT_ROOT.get_or_init(|| effective_uid().is_some_and(|u| u != 0))
    }
    #[cfg(not(unix))]
    false
}

/// The effective uid, from `/proc/self/status` ("Uid:	real	effective	saved	fs").
#[cfg(unix)]
fn effective_uid() -> Option<u32> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    parse_effective_uid(&status)
}

#[cfg(any(unix, test))]
fn parse_effective_uid(status: &str) -> Option<u32> {
    let line = status.lines().find_map(|l| l.strip_prefix("Uid:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

fn write(path: &Path, bytes: &[u8], private: bool) -> Result<()> {
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    }
    // A temp name unique to this write: two threads saving the same file never share one.
    static SEQ: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.{}.tmp", std::process::id(), SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed)));
    let tmp = PathBuf::from(tmp);
    let written = (|| -> std::io::Result<()> {
        use std::io::Write;
        let mut f = create(&tmp, private)?;
        f.write_all(bytes)?;
        f.sync_all() // on disk before the rename publishes it (power cuts)
    })();
    if let Err(e) = written {
        let _ = std::fs::remove_file(&tmp);
        // A folder the app may no longer add files to (webOS 26 after a restart, issue #13), but
        // whose file is still the app's own: write over it in place, not atomic but not lost.
        if e.kind() == std::io::ErrorKind::PermissionDenied && path.is_file() {
            return write_in_place(path, bytes, private).with_context(|| format!("writing {} (in place)", path.display()));
        }
        return Err(e).with_context(|| format!("writing {}", tmp.display()));
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("renaming to {}", path.display()));
    }
    Ok(())
}

fn create(path: &Path, private: bool) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create(true).truncate(true);
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    o.open(path)
}

fn write_in_place(path: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().write(true).truncate(true).open(path)?;
    // A file made before it was private: closed to others before the secret goes in. Best
    // effort: a file system without modes (FAT) refuses it and the write goes on.
    #[cfg(unix)]
    if private {
        use std::os::unix::fs::PermissionsExt;
        let _ = f.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    #[cfg(not(unix))]
    let _ = private;
    f.write_all(bytes)?;
    f.sync_all()
}

/// Serializes `v` as pretty JSON and writes it atomically.
pub fn save_json<T: Serialize>(path: &Path, v: &T) -> Result<()> {
    write_atomic(path, &serde_json::to_vec_pretty(v)?)
}

/// [`save_json`] with [`write_private`].
pub fn save_json_private<T: Serialize>(path: &Path, v: &T) -> Result<()> {
    write_private(path, &serde_json::to_vec_pretty(v)?)
}

/// Loads JSON from `path`; a missing or unreadable/corrupt file yields `T::default()`. A file that
/// was read but does not parse is first moved aside to `<name>.bad`, so the next save does not
/// destroy data a newer or older app version could still read.
pub fn load_json_or_default<T: DeserializeOwned + Default>(path: &Path) -> T {
    let Ok(bytes) = std::fs::read(path) else { return T::default() };
    match serde_json::from_slice(&bytes) {
        Ok(v) => v,
        Err(e) => {
            let bad = bad_path(path);
            eprintln!("[fsutil] {} is damaged ({e}); moved to {}", path.display(), bad.display());
            let _ = std::fs::rename(path, &bad);
            T::default()
        }
    }
}

/// `<path>.bad`, where an unreadable file is kept for inspection.
pub fn bad_path(path: &Path) -> PathBuf {
    let mut p = path.as_os_str().to_owned();
    p.push(".bad");
    PathBuf::from(p)
}

/// The directory `crate::paths::data_file` resolves into ("." when none was set).
pub fn data_dir() -> PathBuf {
    let probe = crate::paths::data_file("x");
    match probe.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.to_path_buf(),
        _ => PathBuf::from("."),
    }
}

/// Unix seconds now.
pub fn now_secs() -> u64 {
    crate::auth::now()
}

/// Days since 1970-01-01 -> (year, month, day). Howard Hinnant's civil_from_days.
pub fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// (year, month, day) -> days since 1970-01-01.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let m = m as i64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// Unix seconds -> "YYYYMMDD-HHMMSS" (UTC), sortable.
pub fn stamp(secs: u64) -> String {
    let (y, mo, d) = civil_from_days((secs / 86_400) as i64);
    let s = secs % 86_400;
    format!("{y:04}{mo:02}{d:02}-{:02}{:02}{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
pub(crate) fn temp_dir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("ytnative-test-{tag}-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(days_from_civil(2024, 2, 29), 19_782);
        assert_eq!(civil_from_days(19_782), (2024, 2, 29));
        assert_eq!(stamp(1_700_000_000), "20231114-221320");
    }

    #[test]
    fn atomic_roundtrip() {
        let d = temp_dir("fsutil");
        let p = d.join("sub/x.json");
        save_json(&p, &vec![1, 2, 3]).unwrap();
        let v: Vec<i32> = load_json_or_default(&p);
        assert_eq!(v, [1, 2, 3]);
        assert!(!d.join("sub/x.json.tmp").exists());
        let missing: Vec<i32> = load_json_or_default(&d.join("nope.json"));
        assert!(missing.is_empty());
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn damaged_file_is_moved_aside() {
        let d = temp_dir("fsutil-bad");
        let p = d.join("x.json");
        std::fs::write(&p, b"{not json").unwrap();
        let v: Vec<i32> = load_json_or_default(&p);
        assert!(v.is_empty());
        assert!(!p.exists());
        assert_eq!(std::fs::read(d.join("x.json.bad")).unwrap(), b"{not json");
        std::fs::remove_dir_all(d).unwrap();
    }

    #[test]
    fn effective_uid_from_proc_status() {
        assert_eq!(parse_effective_uid("Name:	x
Uid:	1000	0	0	0
Gid:	5
"), Some(0));
        assert_eq!(parse_effective_uid("Uid:	0	1000	1000	1000
"), Some(1000));
        assert_eq!(parse_effective_uid("Name:	x
"), None);
    }

    /// Owner-only as a user; as root the default mode (see `write_private`).
    #[cfg(unix)]
    #[test]
    fn private_files_are_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = temp_dir("fsutil-private");
        let p = d.join("accounts.json");
        write_private(&p, b"{}").unwrap();
        // As root the mode follows the umask, so only the user's case is checked.
        if owner_only() {
            assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600);
        }
        std::fs::remove_dir_all(d).unwrap();
    }

    /// Issue #13: a folder that no longer takes new files still saves over the app's own file.
    #[cfg(unix)]
    #[test]
    fn a_closed_folder_saves_in_place() {
        use std::os::unix::fs::PermissionsExt;
        let d = temp_dir("fsutil-closed");
        let p = d.join("accounts.json");
        save_json(&p, &vec![1]).unwrap();
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o555)).unwrap();
        let closed = std::fs::File::create(d.join("new")).is_err(); // false when run as root
        let r = save_json(&p, &vec![2]);
        std::fs::set_permissions(&d, std::fs::Permissions::from_mode(0o755)).unwrap();
        if closed {
            r.unwrap();
            let v: Vec<i32> = load_json_or_default(&p);
            assert_eq!(v, [2]);
        }
        std::fs::remove_dir_all(d).unwrap();
    }
}
