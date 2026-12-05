use std::{
    fs, io,
    path::{Path, PathBuf},
};

const RESTIC_PATH_FILE: &str = "restic-path.json";

pub fn load_restic_path(config_dir: &Path) -> Result<Option<PathBuf>, String> {
    let contents = match fs::read(config_dir.join(RESTIC_PATH_FILE)) {
        Ok(contents) => contents,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(format!(
                "Não foi possível ler o caminho salvo do Restic: {err}"
            ))
        }
    };
    let path: PathBuf = serde_json::from_slice(&contents)
        .map_err(|err| format!("O caminho salvo do Restic é inválido: {err}"))?;
    Ok(path.is_file().then_some(path))
}

pub fn save_restic_path(config_dir: &Path, path: &Path) -> Result<(), String> {
    fs::create_dir_all(config_dir)
        .map_err(|err| format!("Não foi possível criar a pasta de configurações: {err}"))?;
    let contents = serde_json::to_vec(path).map_err(|err| err.to_string())?;
    fs::write(config_dir.join(RESTIC_PATH_FILE), contents)
        .map_err(|err| format!("Não foi possível salvar o caminho do Restic: {err}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct Temporary(PathBuf);
    impl Temporary {
        fn new() -> Self {
            let path = std::env::temp_dir().join(format!(
                "restic-preferences-{}-{}",
                std::process::id(),
                NEXT_ID.fetch_add(1, Ordering::Relaxed)
            ));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn missing_settings_and_removed_executable_fall_back_to_discovery() {
        let temp = Temporary::new();
        assert_eq!(load_restic_path(&temp.0).unwrap(), None);
        let executable = temp.0.join("restic.exe");
        fs::write(&executable, "test executable").unwrap();
        save_restic_path(&temp.0, &executable).unwrap();
        fs::remove_file(&executable).unwrap();
        assert_eq!(load_restic_path(&temp.0).unwrap(), None);
    }

    #[test]
    fn remembers_the_latest_path_across_loads_and_creates_the_config_directory() {
        let temp = Temporary::new();
        let config = temp.0.join("config");
        let first = temp.0.join("Restic antigo.exe");
        let second = temp.0.join("Restic atualizado.exe");
        fs::write(&first, "first").unwrap();
        fs::write(&second, "second").unwrap();
        save_restic_path(&config, &first).unwrap();
        assert_eq!(load_restic_path(&config).unwrap(), Some(first));
        save_restic_path(&config, &second).unwrap();
        assert_eq!(load_restic_path(&config).unwrap(), Some(second));
    }

    #[test]
    fn malformed_settings_return_an_error_instead_of_a_path() {
        let temp = Temporary::new();
        fs::write(temp.0.join(RESTIC_PATH_FILE), "invalid JSON").unwrap();
        assert!(load_restic_path(&temp.0).is_err());
    }
}
