//! The parts of installing over an older version that do not need Windows: reading which data directory
//! a registered service uses, and taking over the data of an installation with the product's old name.

use std::io;
use std::path::{Path, PathBuf};

/// What the product was called before 0.1.0. Only the upgrade path may use these names.
pub const LEGACY_NAME: &str = "ScriptRunner";
pub const LEGACY_EXECUTABLES: [&str; 2] = ["scriptrunner.exe", "scriptrunner-gui.exe"];
const LEGACY_DATABASE: &str = "scriptrunner.db";

/// The database file inside the data directory.
pub const DATABASE: &str = "win-scheduler-optimized.db";

/// The `--data-dir` in a service's registered command line, quoted or not.
pub fn data_dir_in_command_line(command_line: &str) -> Option<PathBuf> {
    let (_, rest) = command_line.split_once("--data-dir")?;
    let rest = rest.trim_start();
    let value = match rest.strip_prefix('"') {
        Some(quoted) => quoted.split('"').next()?,
        None => rest.split_whitespace().next()?,
    };
    // A quoted path that ends in a backslash is registered with that backslash doubled.
    let trimmed = value.trim_end_matches('\\');
    match trimmed {
        "" => None,
        drive if drive.ends_with(':') => Some(PathBuf::from(format!("{drive}\\"))),
        path => Some(PathBuf::from(path)),
    }
}

/// Whether two Windows paths name the same directory, as far as their text tells.
pub fn same_dir(a: &Path, b: &Path) -> bool {
    let normal = |path: &Path| {
        path.to_string_lossy()
            .replace('/', "\\")
            .trim_end_matches('\\')
            .to_lowercase()
    };
    normal(a) == normal(b)
}

#[derive(Debug, PartialEq, Eq)]
pub enum Migration {
    /// There is no old data.
    Nothing,
    Done,
    /// `to` already exists, so the old data was left where it is.
    TargetExists,
}

/// Takes over the data of an old installation: renames the database and, when `to` is another directory,
/// moves the directory there. The service that used it must have stopped.
///
/// The database is renamed before the move, and its main file after the `-wal` and `-shm` ones, so that
/// running this again finishes what a failure interrupted.
pub fn migrate_legacy_data(from: &Path, to: &Path) -> io::Result<Migration> {
    if !from.try_exists()? {
        return Ok(Migration::Nothing);
    }
    let moving = !same_dir(from, to);
    if moving && to.try_exists()? {
        return Ok(Migration::TargetExists);
    }
    let mut changed = moving;
    if !from.join(DATABASE).try_exists()? {
        for suffix in ["-wal", "-shm", ""] {
            let old = from.join(format!("{LEGACY_DATABASE}{suffix}"));
            if old.try_exists()? {
                std::fs::rename(&old, from.join(format!("{DATABASE}{suffix}")))?;
                changed = true;
            }
        }
    }
    if moving {
        std::fs::rename(from, to)?;
    }
    Ok(if changed { Migration::Done } else { Migration::Nothing })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn the_data_directory_is_read_from_the_command_line() {
        let dir = |line| data_dir_in_command_line(line).map(|dir| dir.to_string_lossy().into_owned());
        assert_eq!(
            dir(r#""C:\Program Files\X\x.exe" service run --data-dir C:\ProgramData\X"#).as_deref(),
            Some(r"C:\ProgramData\X")
        );
        assert_eq!(
            dir(r#"C:\x.exe service run --data-dir "D:\my data\\""#).as_deref(),
            Some(r"D:\my data")
        );
        assert_eq!(dir(r"C:\x.exe service run --data-dir D:\").as_deref(), Some(r"D:\"));
        assert_eq!(dir(r"C:\x.exe service run"), None);
        assert_eq!(dir(r"C:\x.exe service run --data-dir "), None);
    }

    #[test]
    fn windows_paths_compare_without_case_or_trailing_separator() {
        assert!(same_dir(Path::new(r"C:\Data\"), Path::new("c:/data")));
        assert!(!same_dir(Path::new(r"C:\Data"), Path::new(r"C:\Data2")));
    }

    fn legacy(dir: &Path) {
        fs::create_dir_all(dir.join("logs")).unwrap();
        fs::write(dir.join("logs").join("a.log"), "log").unwrap();
        fs::write(dir.join("scriptrunner.db"), "db").unwrap();
        fs::write(dir.join("scriptrunner.db-wal"), "wal").unwrap();
    }

    fn assert_migrated(dir: &Path) {
        assert_eq!(fs::read_to_string(dir.join(DATABASE)).unwrap(), "db");
        assert_eq!(fs::read_to_string(dir.join(format!("{DATABASE}-wal"))).unwrap(), "wal");
        assert_eq!(fs::read_to_string(dir.join("logs").join("a.log")).unwrap(), "log");
        assert!(!dir.join("scriptrunner.db").exists());
    }

    #[test]
    fn old_data_moves_to_the_new_directory() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new"));
        legacy(&from);
        assert_eq!(migrate_legacy_data(&from, &to).unwrap(), Migration::Done);
        assert_migrated(&to);
        assert!(!from.exists());
        assert_eq!(migrate_legacy_data(&from, &to).unwrap(), Migration::Nothing);
    }

    #[test]
    fn a_directory_the_user_chose_stays_where_it_is() {
        let root = tempfile::tempdir().unwrap();
        legacy(root.path());
        assert_eq!(migrate_legacy_data(root.path(), root.path()).unwrap(), Migration::Done);
        assert_migrated(root.path());
        assert_eq!(
            migrate_legacy_data(root.path(), root.path()).unwrap(),
            Migration::Nothing
        );
    }

    #[test]
    fn an_interrupted_migration_is_finished_by_the_next_one() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new"));
        legacy(&from);
        fs::rename(from.join("scriptrunner.db-wal"), from.join(format!("{DATABASE}-wal"))).unwrap();
        assert_eq!(migrate_legacy_data(&from, &to).unwrap(), Migration::Done);
        assert_migrated(&to);
    }

    #[test]
    fn existing_data_is_never_overwritten() {
        let root = tempfile::tempdir().unwrap();
        let (from, to) = (root.path().join("old"), root.path().join("new"));
        legacy(&from);
        fs::create_dir(&to).unwrap();
        assert_eq!(migrate_legacy_data(&from, &to).unwrap(), Migration::TargetExists);
        assert!(from.join("scriptrunner.db").exists());
    }
}
