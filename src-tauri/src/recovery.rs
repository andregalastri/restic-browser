//! Restore one selected item as a new snapshot-labelled copy.
//!
//! Restic writes into a private staging directory on the destination volume.
//! Publishing uses an atomic, non-replacing rename, including when another
//! recovery finishes at the same time. The original item is never a target.

use std::{
    fs, io,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT_STAGING_ID: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug)]
pub enum Platform {
    Windows,
    Unix,
}

impl Platform {
    pub fn current() -> Self {
        if cfg!(windows) {
            Self::Windows
        } else {
            Self::Unix
        }
    }
}

/// A validated selection. Paths here are snapshot paths, not local paths.
#[derive(Debug)]
pub struct Selection {
    pub snapshot_id: String,
    pub snapshot_parent: String,
    pub name: String,
    pub is_directory: bool,
}

impl Selection {
    pub fn new(
        snapshot_id: &str,
        path: &str,
        name: &str,
        is_directory: bool,
    ) -> Result<Self, String> {
        if snapshot_id.len() != 64 || !snapshot_id.bytes().all(|c| c.is_ascii_hexdigit()) {
            return Err("Código da versão do backup inválido".into());
        }
        if name.is_empty() || matches!(name, "." | "..") || name.contains(['/', '\\', '\0']) {
            return Err("Selecione um arquivo ou uma pasta individual".into());
        }
        if !path.starts_with('/') || path.contains('\0') {
            return Err("Caminho inválido na versão do backup".into());
        }
        let path = path.trim_end_matches('/');
        if path.split('/').any(|part| matches!(part, "." | "..")) {
            return Err("Caminho inválido na versão do backup".into());
        }
        let (parent, leaf) = path
            .rsplit_once('/')
            .ok_or("Caminho inválido na versão do backup")?;
        if leaf != name {
            return Err("O nome selecionado não corresponde ao caminho na versão do backup".into());
        }
        Ok(Self {
            snapshot_id: snapshot_id.to_ascii_lowercase(),
            snapshot_parent: if parent.is_empty() {
                "/".into()
            } else {
                parent.into()
            },
            name: name.into(),
            is_directory,
        })
    }

    pub fn short_id(&self) -> &str {
        &self.snapshot_id[..8]
    }

    /// Root the restore at the selected item's parent, so ancestor directories
    /// such as C/Users/... are not recreated in the chosen destination.
    pub fn restore_args(&self, staging: &Path) -> Vec<String> {
        let mut literal = String::from("/");
        for c in self.name.chars() {
            // Restic uses the host's filepath matcher: on Windows a backslash
            // is a separator, not an escape. Character classes are portable.
            // A closing ']' outside a class is already a literal character.
            match c {
                '[' => literal.push_str("[[]"),
                '*' => literal.push_str("[*]"),
                '?' => literal.push_str("[?]"),
                _ => literal.push(c),
            }
        }
        vec![
            "restore".into(),
            format!("{}:{}", self.snapshot_id, self.snapshot_parent),
            "--target".into(),
            staging.to_string_lossy().into_owned(),
            "--include".into(),
            literal,
        ]
    }

    fn copy_name(&self, copy: u64) -> String {
        let (stem, extension) = if self.is_directory {
            (self.name.as_str(), "")
        } else {
            match self.name.rfind('.') {
                Some(index) if index > 0 => (&self.name[..index], &self.name[index..]),
                _ => (self.name.as_str(), ""),
            }
        };
        let counter = if copy == 1 {
            String::new()
        } else {
            format!("-{copy}")
        };
        format!("{stem}-{}{counter}{extension}", self.short_id())
    }
}

/// Convert an original snapshot path only when its source platform is known.
/// In particular, /C/... must never become a directory named C on Unix.
pub fn original_parent(
    path: &str,
    snapshot_paths: &[String],
    platform: Platform,
) -> Result<PathBuf, String> {
    let windows_source = snapshot_paths.iter().any(|p| {
        let p = p.as_bytes();
        (p.len() >= 3 && p[0].is_ascii_alphabetic() && p[1] == b':' && matches!(p[2], b'/' | b'\\'))
            || p.starts_with(b"\\\\")
            || p.starts_with(b"//")
    });
    let invalid =
        || "A pasta original não está disponível neste computador. Use a opção Baixar.".to_string();
    match platform {
        Platform::Windows => {
            if !windows_source {
                return Err(invalid());
            }
            let normalized = path.replace('\\', "/");
            let components: Vec<_> = normalized.split('/').filter(|c| !c.is_empty()).collect();
            if components
                .iter()
                .any(|c| matches!(*c, "." | "..") || c.contains([':', '\0']))
            {
                return Err(invalid());
            }
            if normalized.starts_with("//") {
                // Restic stores UNC paths as /\\server\share/folder/file.
                if components.len() < 3 {
                    return Err(invalid());
                }
                let parent = format!("\\\\{}", components[..components.len() - 1].join("\\"));
                Ok(PathBuf::from(parent))
            } else {
                if components.len() < 2
                    || components[0].len() != 1
                    || !components[0].as_bytes()[0].is_ascii_alphabetic()
                {
                    return Err(invalid());
                }
                let mut parent = format!("{}:\\", components[0]);
                parent.push_str(&components[1..components.len() - 1].join("\\"));
                Ok(PathBuf::from(parent))
            }
        }
        Platform::Unix => {
            if windows_source
                || !path.starts_with('/')
                || path == "/"
                || path.contains('\0')
                || path.split('/').any(|c| matches!(c, "." | ".."))
            {
                return Err(invalid());
            }
            Path::new(path)
                .parent()
                .map(Path::to_path_buf)
                .ok_or_else(invalid)
        }
    }
}

struct Staging(PathBuf);

impl Staging {
    fn new(parent: &Path) -> io::Result<Self> {
        loop {
            let id = NEXT_STAGING_ID.fetch_add(1, Ordering::Relaxed);
            let path = parent.join(format!(".restic-recovery-{}-{id}", std::process::id()));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(err) => return Err(err),
            }
        }
    }
}

impl Drop for Staging {
    fn drop(&mut self) {
        // This directory contains only this operation's temporary data.
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub fn recover(
    selection: &Selection,
    parent: &Path,
    run_restic: impl FnOnce(&[String]) -> Result<(), String>,
) -> Result<PathBuf, String> {
    recover_with_confirmation(selection, parent, |_| true, run_restic)?
        .ok_or_else(|| "Recuperação cancelada".into())
}

fn available_target(selection: &Selection, parent: &Path) -> Result<PathBuf, String> {
    for counter in 1..=u64::MAX {
        let target = parent.join(selection.copy_name(counter));
        match fs::symlink_metadata(&target) {
            Ok(_) => continue,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(target),
            Err(err) => {
                return Err(format!(
                    "Não foi possível verificar o destino da cópia: {err}"
                ))
            }
        }
    }
    Err("Não há um nome disponível para a cópia recuperada".into())
}

/// Confirm the exact destination before creating directories or running Restic.
/// If a concurrent recovery takes that name, confirm the new name as well.
pub fn recover_with_confirmation(
    selection: &Selection,
    parent: &Path,
    mut confirm: impl FnMut(&Path) -> bool,
    run_restic: impl FnOnce(&[String]) -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    let mut target = available_target(selection, parent)?;
    if !confirm(&target) {
        return Ok(None);
    }
    fs::create_dir_all(parent)
        .map_err(|err| format!("Não foi possível criar a pasta de recuperação: {err}"))?;
    let staging = Staging::new(parent)
        .map_err(|err| format!("Não foi possível preparar a recuperação: {err}"))?;
    run_restic(&selection.restore_args(&staging.0))?;
    let restored = staging.0.join(&selection.name);
    fs::symlink_metadata(&restored)
        .map_err(|err| format!("O Restic não recuperou o item selecionado: {err}"))?;
    loop {
        match rename_without_replacing(&restored, &target) {
            Ok(()) => return Ok(Some(target)),
            Err(err)
                if err.kind() == io::ErrorKind::AlreadyExists
                    || fs::symlink_metadata(&target).is_ok() =>
            {
                target = available_target(selection, parent)?;
                if !confirm(&target) {
                    return Ok(None);
                }
            }
            Err(err) => return Err(format!("Não foi possível salvar a cópia recuperada: {err}")),
        }
    }
}

/// Same-volume move that atomically refuses existing files, folders and links.
#[cfg(windows)]
fn rename_without_replacing(source: &Path, target: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let source: Vec<_> = source.as_os_str().encode_wide().chain(Some(0)).collect();
    let target: Vec<_> = target.as_os_str().encode_wide().chain(Some(0)).collect();
    // No MOVEFILE_REPLACE_EXISTING flag: an existing item must stay untouched.
    if unsafe { MoveFileExW(source.as_ptr(), target.as_ptr(), 0) } != 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(unix)]
fn rename_without_replacing(source: &Path, target: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let source = CString::new(source.as_os_str().as_bytes())?;
    let target = CString::new(target.as_os_str().as_bytes())?;
    #[cfg(target_os = "linux")]
    let result = unsafe {
        nix::libc::renameat2(
            nix::libc::AT_FDCWD,
            source.as_ptr(),
            nix::libc::AT_FDCWD,
            target.as_ptr(),
            nix::libc::RENAME_NOREPLACE,
        )
    };
    #[cfg(target_os = "macos")]
    let result =
        unsafe { nix::libc::renamex_np(source.as_ptr(), target.as_ptr(), nix::libc::RENAME_EXCL) };
    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
    return Err(io::Error::new(
        io::ErrorKind::Unsupported,
        "A recuperação sem sobrescrever arquivos não está disponível neste sistema",
    ));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    if result == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const ID: &str = "a3d1cc120123456789abcdef0123456789abcdef0123456789abcdef01234567";

    fn file(name: &str) -> Selection {
        Selection::new(ID, &format!("/C/Docs/{name}"), name, false).unwrap()
    }

    fn temporary() -> Staging {
        Staging::new(&std::env::temp_dir()).unwrap()
    }

    #[test]
    fn names_keep_extensions_and_only_label_the_selected_folder() {
        assert_eq!(file("texto.txt").copy_name(1), "texto-a3d1cc12.txt");
        assert_eq!(file("texto.txt").copy_name(2), "texto-a3d1cc12-2.txt");
        assert_eq!(file("README").copy_name(1), "README-a3d1cc12");
        assert_eq!(file(".env").copy_name(1), ".env-a3d1cc12");
        let folder = Selection::new(ID, "/C/Docs/Folder.name", "Folder.name", true).unwrap();
        assert_eq!(folder.copy_name(1), "Folder.name-a3d1cc12");
    }

    #[test]
    fn selection_is_literal_and_rooted_at_its_parent() {
        let selection = file("Relatório [2026].txt");
        let args = selection.restore_args(Path::new("output"));
        assert_eq!(args[1], format!("{ID}:/C/Docs"));
        assert_eq!(args[5], "/Relatório [[]2026].txt");
        assert_eq!(
            file("[one][two].txt").restore_args(Path::new("out"))[5],
            "/[[]one][[]two].txt"
        );
        assert_eq!(
            file("closing].txt").restore_args(Path::new("out"))[5],
            "/closing].txt"
        );
        assert_eq!(
            file("literal*?.txt").restore_args(Path::new("out"))[5],
            "/literal[*][?].txt"
        );
        assert!(Selection::new(ID, "/C/../secret", "secret", false).is_err());
        assert!(Selection::new(ID, "/C/Docs/file", "different", false).is_err());
        assert!(Selection::new(ID, "/", "", true).is_err());
    }

    #[test]
    fn original_windows_paths_do_not_turn_into_unix_directories() {
        let paths = vec!["C:\\Docs".into()];
        assert_eq!(
            original_parent("/C/Docs/texto.txt", &paths, Platform::Windows).unwrap(),
            PathBuf::from("C:\\Docs")
        );
        assert_eq!(
            original_parent("/D/texto.txt", &paths, Platform::Windows).unwrap(),
            PathBuf::from("D:\\")
        );
        assert!(original_parent("/C", &paths, Platform::Windows).is_err());
        assert!(original_parent("/C/Docs/texto.txt", &paths, Platform::Unix).is_err());
        assert!(original_parent(
            "/home/user/texto.txt",
            &["/home/user".into()],
            Platform::Windows
        )
        .is_err());
        assert!(original_parent("/C/../texto.txt", &paths, Platform::Windows).is_err());
        assert_eq!(
            original_parent(
                "/home/user/texto.txt",
                &["/home/user".into()],
                Platform::Unix
            )
            .unwrap(),
            PathBuf::from("/home/user")
        );
        let unc = vec![r"\\server\share\Docs".into()];
        assert_eq!(
            original_parent(r"/\\server\share/Docs/texto.txt", &unc, Platform::Windows).unwrap(),
            PathBuf::from(r"\\server\share\Docs")
        );
    }

    #[test]
    fn files_and_existing_copies_are_never_overwritten() {
        let temp = temporary();
        fs::write(temp.0.join("texto.txt"), "current").unwrap();
        fs::write(temp.0.join("texto-a3d1cc12.txt"), "older recovery").unwrap();
        let selection = file("texto.txt");
        let target = recover(&selection, &temp.0, |args| {
            fs::write(Path::new(&args[3]).join("texto.txt"), "backup").unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(target.file_name().unwrap(), "texto-a3d1cc12-2.txt");
        assert_eq!(fs::read_to_string(target).unwrap(), "backup");
        assert_eq!(
            fs::read_to_string(temp.0.join("texto.txt")).unwrap(),
            "current"
        );
        assert_eq!(
            fs::read_to_string(temp.0.join("texto-a3d1cc12.txt")).unwrap(),
            "older recovery"
        );
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 3);
    }

    #[test]
    fn cancelling_confirmation_does_not_create_directories_or_run_restic() {
        let temp = temporary();
        let parent = temp.0.join("missing");
        let target = recover_with_confirmation(
            &file("texto.txt"),
            &parent,
            |target| {
                assert_eq!(target, parent.join("texto-a3d1cc12.txt"));
                false
            },
            |_| panic!("Restic must not run after cancellation"),
        )
        .unwrap();
        assert!(target.is_none());
        assert!(!parent.exists());
    }

    #[test]
    fn confirmation_uses_the_available_name_for_files_and_folders() {
        let temp = temporary();
        for is_directory in [false, true] {
            let selection =
                Selection::new(ID, "/C/Docs/item.txt", "item.txt", is_directory).unwrap();
            fs::write(temp.0.join(selection.copy_name(1)), "existing copy").unwrap();
            let target = recover_with_confirmation(
                &selection,
                &temp.0,
                |target| {
                    assert_eq!(target, temp.0.join(selection.copy_name(2)));
                    true
                },
                |args| {
                    let restored = Path::new(&args[3]).join("item.txt");
                    if is_directory {
                        fs::create_dir(&restored).unwrap();
                        fs::write(restored.join("inside.txt"), "backup").unwrap();
                    } else {
                        fs::write(restored, "backup").unwrap();
                    }
                    Ok(())
                },
            )
            .unwrap()
            .unwrap();
            assert_eq!(target, temp.0.join(selection.copy_name(2)));
            assert_eq!(
                fs::read_to_string(temp.0.join(selection.copy_name(1))).unwrap(),
                "existing copy"
            );
        }
    }

    #[test]
    fn concurrent_name_conflict_requires_confirmation_of_the_new_destination() {
        let temp = temporary();
        let mut confirmations = 0;
        let result = recover_with_confirmation(
            &file("texto.txt"),
            &temp.0,
            |target| {
                confirmations += 1;
                if confirmations == 1 {
                    assert_eq!(target, temp.0.join("texto-a3d1cc12.txt"));
                    true
                } else {
                    assert_eq!(target, temp.0.join("texto-a3d1cc12-2.txt"));
                    false
                }
            },
            |args| {
                fs::write(Path::new(&args[3]).join("texto.txt"), "backup").unwrap();
                // Another operation takes the confirmed name while Restic is running.
                fs::write(temp.0.join("texto-a3d1cc12.txt"), "other recovery").unwrap();
                Ok(())
            },
        )
        .unwrap();
        assert!(result.is_none());
        assert_eq!(confirmations, 2);
        assert_eq!(
            fs::read_to_string(temp.0.join("texto-a3d1cc12.txt")).unwrap(),
            "other recovery"
        );
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 1);
    }

    #[test]
    fn folders_keep_their_contents_without_ancestor_directories() {
        let temp = temporary();
        fs::create_dir(temp.0.join("Docs-a3d1cc12")).unwrap();
        let selection = Selection::new(ID, "/C/Docs", "Docs", true).unwrap();
        let target = recover(&selection, &temp.0, |args| {
            let folder = Path::new(&args[3]).join("Docs/subfolder");
            fs::create_dir_all(&folder).unwrap();
            fs::write(folder.join("texto.txt"), "backup").unwrap();
            Ok(())
        })
        .unwrap();
        assert_eq!(target.file_name().unwrap(), "Docs-a3d1cc12-2");
        assert_eq!(
            fs::read_to_string(target.join("subfolder/texto.txt")).unwrap(),
            "backup"
        );
        assert!(!target.join("C").exists());
    }

    #[test]
    fn failures_do_not_publish_partial_copies() {
        let temp = temporary();
        let result = recover(&file("texto.txt"), &temp.0, |args| {
            fs::write(Path::new(&args[3]).join("texto.txt"), "incomplete").unwrap();
            Err("Restic failed".into())
        });
        assert!(result.is_err());
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }

    #[test]
    fn concurrent_recoveries_get_distinct_names() {
        let temp = temporary();
        let parent = &temp.0;
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..8)
                .map(|i| {
                    scope.spawn(move || {
                        recover(&file("texto.txt"), parent, |args| {
                            fs::write(Path::new(&args[3]).join("texto.txt"), i.to_string())
                                .unwrap();
                            Ok(())
                        })
                        .unwrap()
                    })
                })
                .collect();
            let paths: std::collections::HashSet<_> =
                workers.into_iter().map(|t| t.join().unwrap()).collect();
            assert_eq!(paths.len(), 8);
        });
        assert_eq!(fs::read_dir(parent).unwrap().count(), 8);
    }

    /// Run explicitly with RESTIC_TEST_BINARY set to a real restic executable.
    #[test]
    #[ignore = "Requires RESTIC_TEST_BINARY; creates an isolated test repository"]
    fn restic_round_trip() {
        use std::process::{Command, Output};
        let binary = std::env::var_os("RESTIC_TEST_BINARY")
            .expect("Set RESTIC_TEST_BINARY to the restic executable");
        let temp = temporary();
        let repository = temp.0.join("repository");
        let source = temp.0.join("source with spaces");
        let output = temp.0.join("recovered");
        let folder = source.join("Folder [one]");
        fs::create_dir_all(folder.join("nested")).unwrap();
        fs::write(folder.join("nested/inside.txt"), "nested backup").unwrap();
        let file_name = "Relatório [2026].txt";
        fs::write(source.join(file_name), "backup version").unwrap();
        // Unescaped bracket patterns can match these different items instead.
        fs::write(source.join("Relatório 2.txt"), "not the selected file").unwrap();
        fs::create_dir(source.join("Folder o")).unwrap();
        fs::write(
            source.join("Folder o/unrelated.txt"),
            "not the selected folder",
        )
        .unwrap();
        fs::write(source.join("unrelated.txt"), "do not recover this").unwrap();
        let modified = fs::metadata(source.join(file_name))
            .unwrap()
            .modified()
            .unwrap();
        let run = |args: &[&str]| -> Output {
            Command::new(&binary)
                .env("RESTIC_REPOSITORY", &repository)
                .env("RESTIC_REPOSITORY_FILE", "")
                .env("RESTIC_PASSWORD", "isolated-recovery-test")
                .env("RESTIC_PASSWORD_FILE", "")
                .args(args)
                .output()
                .unwrap()
        };
        let init = run(&["init"]);
        assert!(
            init.status.success(),
            "{}",
            String::from_utf8_lossy(&init.stderr)
        );
        let backup = run(&["backup", "--json", source.to_str().unwrap()]);
        assert!(
            backup.status.success(),
            "{}",
            String::from_utf8_lossy(&backup.stderr)
        );
        let snapshot = String::from_utf8(backup.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str::<serde_json::Value>(line).ok())
            .find_map(|value| value["snapshot_id"].as_str().map(String::from))
            .unwrap();
        let listing = run(&["ls", "--json", &snapshot]);
        assert!(listing.status.success());
        let nodes: Vec<serde_json::Value> = String::from_utf8(listing.stdout)
            .unwrap()
            .lines()
            .filter_map(|line| serde_json::from_str(line).ok())
            .collect();
        let selection = |name: &str, is_directory| {
            let node = nodes.iter().find(|value| value["name"] == name).unwrap();
            Selection::new(
                &snapshot,
                node["path"].as_str().unwrap(),
                name,
                is_directory,
            )
            .unwrap()
        };
        let execute = |args: &[String]| -> Result<(), String> {
            let args: Vec<_> = args.iter().map(String::as_str).collect();
            let result = run(&args);
            if result.status.success() {
                assert_eq!(
                    fs::read_dir(Path::new(args[3])).unwrap().count(),
                    1,
                    "The restore must select only the exact file or folder"
                );
                Ok(())
            } else {
                Err(String::from_utf8_lossy(&result.stderr).into_owned())
            }
        };
        // The original has changed since the snapshot: it must stay unchanged.
        fs::write(source.join(file_name), "current version").unwrap();
        let selected_file = selection(file_name, false);
        let recovered = recover(&selected_file, &output, execute).unwrap();
        assert_eq!(recovered.parent().unwrap(), output);
        assert_eq!(fs::read_to_string(&recovered).unwrap(), "backup version");
        assert_eq!(
            fs::metadata(&recovered).unwrap().modified().unwrap(),
            modified
        );
        assert_eq!(
            fs::read_to_string(source.join(file_name)).unwrap(),
            "current version"
        );
        assert_eq!(fs::read_dir(&output).unwrap().count(), 1);
        let second = recover(&selected_file, &output, execute).unwrap();
        assert_ne!(second, recovered);
        assert!(second
            .file_name()
            .unwrap()
            .to_string_lossy()
            .ends_with("-2.txt"));
        // A selected folder keeps its own nested structure, without ancestors.
        let recovered_folder = recover(&selection("Folder [one]", true), &output, execute).unwrap();
        assert_eq!(
            fs::read_to_string(recovered_folder.join("nested/inside.txt")).unwrap(),
            "nested backup"
        );
        assert_eq!(fs::read_dir(&recovered_folder).unwrap().count(), 1);
        assert_eq!(fs::read_dir(&output).unwrap().count(), 3);
        // Also use the original parent, as the clock action does.
        let paths = vec![source.to_string_lossy().into_owned()];
        let node = nodes
            .iter()
            .find(|value| value["name"] == file_name)
            .unwrap();
        let original =
            original_parent(node["path"].as_str().unwrap(), &paths, Platform::current()).unwrap();
        let copy = recover(&selected_file, &original, execute).unwrap();
        assert_eq!(copy.parent().unwrap(), source);
        assert_eq!(fs::read_to_string(copy).unwrap(), "backup version");
        assert_eq!(
            fs::read_to_string(source.join(file_name)).unwrap(),
            "current version"
        );
    }
}
