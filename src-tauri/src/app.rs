use std::{
    collections::{HashMap, HashSet},
    fs,
    path::PathBuf,
    sync::RwLock,
};

use tauri::Manager;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};

use semver::Version;

use crate::{preferences, recovery, restic};

// -------------------------------------------------------------------------------------------------

/// Internal app state.
#[derive(Debug, Default, Clone)]
pub struct AppState {
    restic: restic::Program,
    location: restic::Location,
    snapshot_ids: HashSet<String>,
    snapshot_paths: HashMap<String, Vec<String>>,
    temp_dir: PathBuf,
}

impl AppState {
    pub fn new(restic: restic::Program, location: restic::Location, temp_dir: PathBuf) -> Self {
        let snapshot_ids = HashSet::default();
        Self {
            restic,
            location,
            snapshot_ids,
            snapshot_paths: HashMap::new(),
            temp_dir,
        }
    }

    pub fn temp_dir(&self) -> &PathBuf {
        &self.temp_dir
    }

    pub fn verify_restic_path(&self) -> Result<(), String> {
        if self.restic.restic_path().as_os_str().is_empty() {
            return Err("Nenhum executável do Restic foi definido".to_string());
        } else if !self.restic.restic_path().exists() {
            return Err(format!(
                "O executável do Restic '{}' não existe ou não pode ser acessado.",
                self.restic.restic_path().to_string_lossy()
            ));
        } else if self.restic.restic_version().is_none() {
            return Err(format!(
                "Não foi possível consultar a versão do Restic. O arquivo '{}' é um executável válido do Restic?",
                self.restic.restic_path().to_string_lossy()
            ));
        }
        Ok(())
    }

    pub fn verify_location(&self) -> Result<(), String> {
        if self.location.path.is_empty() {
            return Err("Nenhum repositório foi definido".to_string());
        }
        if self.location.allow_empty_password
            && self
                .restic
                .restic_version()
                .as_ref()
                .is_some_and(|v| v < &Version::new(0, 17, 0))
        {
            return Err(format!(
                "Senhas vazias exigem o Restic 0.17.0 ou mais recente.
A versão instalada do Restic é {}",
                self.restic
                    .restic_version()
                    .clone()
                    .unwrap_or_else(|| Version::new(0, 0, 0))
            ));
        }
        Ok(())
    }

    pub fn verify_snapshot(&self, snapshot_id: &str) -> Result<(), String> {
        self.snapshot_ids.get(snapshot_id).ok_or(format!(
            "Não foi possível localizar a versão do backup com o código {snapshot_id}"
        ))?;
        Ok(())
    }
}

// -------------------------------------------------------------------------------------------------

/// Send + sync app state, as held and passed by tauri.
pub struct SharedAppState {
    state: RwLock<AppState>,
}

impl SharedAppState {
    /// Create a new shared app state from an "unshared" app state.
    pub fn new(app_state: AppState) -> Self {
        Self {
            state: RwLock::new(app_state),
        }
    }

    /// return a copy of the current app state.
    pub fn get(&self) -> Result<AppState, String> {
        let state = self
            .state
            .try_read()
            .map_err(|err| format!("Não foi possível consultar o estado do aplicativo: {err}"))?;
        Ok(state.clone())
    }

    /// update `restic` property in the shared app state.
    fn update_restic(&self, restic: restic::Program) -> Result<(), String> {
        self.state
            .try_write()
            .map_err(|err| format!("Não foi possível atualizar o estado do aplicativo: {err}"))?
            .restic = restic;
        Ok(())
    }

    /// update `location` property in the shared app state.
    fn update_location(&self, location: restic::Location) -> Result<(), String> {
        self.state
            .try_write()
            .map_err(|err| format!("Não foi possível atualizar o estado do aplicativo: {err}"))?
            .location = location;
        Ok(())
    }

    /// Keep IDs and original source paths from the same snapshot listing.
    fn update_snapshots(&self, snapshots: &[restic::Snapshot]) -> Result<(), String> {
        let mut state = self
            .state
            .try_write()
            .map_err(|err| format!("Não foi possível atualizar o estado do aplicativo: {err}"))?;
        state.snapshot_ids = snapshots.iter().map(|s| s.id.clone()).collect();
        state.snapshot_paths = snapshots
            .iter()
            .map(|s| (s.id.clone(), s.paths.clone()))
            .collect();
        Ok(())
    }
}

// -------------------------------------------------------------------------------------------------

#[tauri::command]
pub fn open_file_or_url(path: String) -> Result<(), String> {
    open::that(path).map_err(|err| err.to_string())
}

#[tauri::command]
pub fn supported_repo_location_types() -> Result<Vec<restic::LocationTypeInfo>, String> {
    Ok(restic::supported_location_types())
}

#[tauri::command]
pub fn default_repo_location(
    app_state: tauri::State<SharedAppState>,
) -> Result<restic::Location, String> {
    Ok(app_state.get()?.location)
}

#[tauri::command(async)] // NB: async! not on main thread, else the dialogs may freeze
pub fn verify_restic_path(
    app_state: tauri::State<SharedAppState>,
    app_window: tauri::Window,
) -> Result<(), String> {
    // verify that restic binary is set
    let state = app_state.get()?;
    if state.verify_restic_path().is_err() {
        // aks user to resolve restic path
        app_window
            .app_handle()
            .dialog()
            .message(
                "Não foi possível localizar um executável válido do Restic.\n
Selecione o executável do Restic na próxima janela.",
            )
            .blocking_show();
        let restic_path = app_window
            .app_handle()
            .dialog()
            .file()
            .set_title("Localizar executável do Restic")
            .set_file_name(restic::RESTIC_EXECTUABLE_NAME)
            .blocking_pick_file()
            .and_then(|f| f.into_path().ok());
        log::info!(
            "Executável do Restic selecionado pelo usuário: '{}'",
            restic_path.clone().unwrap_or_default().display()
        );
        if let Some(restic_path) = restic_path {
            let rclone_path = state.restic.rclone_path().clone();
            app_state.update_restic(restic::Program::new(restic_path, rclone_path))?;
        }
    }
    let state = app_state.get()?;
    state.verify_restic_path()?;
    match app_window.app_handle().path().app_config_dir() {
        Ok(config_dir) => {
            if let Err(err) = preferences::save_restic_path(&config_dir, state.restic.restic_path())
            {
                log::warn!("{err}");
            }
        }
        Err(err) => log::warn!("Não foi possível obter a pasta de configurações: {err}"),
    }
    Ok(())
}

#[tauri::command]
pub fn open_repository(
    location: restic::Location,
    app_state: tauri::State<SharedAppState>,
) -> Result<(), String> {
    log::info!("Abrindo repositório: '{}'...", location.path);
    // unwrap app state
    let state = app_state.get()?;
    state.verify_restic_path()?;
    // update location in app state
    app_state.update_location(location)
}

#[tauri::command(async)]
pub fn get_snapshots(
    app_state: tauri::State<SharedAppState>,
) -> Result<Vec<restic::Snapshot>, String> {
    // unwrap app state
    let state = app_state.get()?;
    state.verify_restic_path()?;
    state.verify_location()?;
    // run command
    log::info!("Carregando versões do backup do repositório...");
    let command_output = state
        .restic
        .run(&state.location, &["snapshots", "--json"], "fetch_snapshots")
        .map_err(|err| err.to_string())?;
    let snapshots = serde_json::from_str::<Vec<restic::Snapshot>>(&command_output)
        .map_err(|err| err.to_string())?;
    // update snapshot cache
    app_state.update_snapshots(&snapshots)?;
    // return snapshots
    Ok(snapshots)
}

#[tauri::command(async)]
pub fn get_files(
    snapshot_id: String,
    path: String,
    app_state: tauri::State<SharedAppState>,
) -> Result<Vec<restic::File>, String> {
    // unwrap app state
    let state = app_state.get()?;
    state.verify_restic_path()?;
    state.verify_location()?;
    state.verify_snapshot(&snapshot_id)?;
    // run command
    log::info!(
        "Carregando arquivos da versão '{}' no caminho '{}'...",
        snapshot_id,
        path
    );
    let command_output = state
        .restic
        .run(
            &state.location,
            &["ls", &snapshot_id, "--json", &path],
            "fetch_files",
        )
        .map_err(|err| err.to_string())?;
    let mut files = vec![];
    for line in command_output.split('\n').skip(1) {
        if line.is_empty() || !line.starts_with('{') {
            // Skip first/blank/malformed lines
            continue;
        }
        let file = serde_json::from_str::<restic::File>(line).map_err(|err| err.to_string())?;
        files.push(file);
    }
    Ok(files)
}

#[tauri::command(async)]
pub fn dump_file_to_temp(
    snapshot_id: String,
    file: restic::File,
    app_state: tauri::State<SharedAppState>,
    _app_window: tauri::Window,
) -> Result<String, String> {
    // unwrap app state
    let state = app_state.get()?;
    state.verify_restic_path()?;
    state.verify_location()?;
    state.verify_snapshot(&snapshot_id)?;
    // set target file name
    let target_file_name = if file.type_ == "dir" {
        state.temp_dir().join(file.name.clone() + ".zip")
    } else {
        state.temp_dir().join(file.name.clone())
    };
    let target_file = fs::File::create(target_file_name.clone())
        .map_err(|err| format!("Não foi possível criar o arquivo de destino: {err}"))?;
    // run dump command
    log::info!(
        "Visualizando arquivo '{}' da versão '{}'...",
        file.name,
        snapshot_id
    );
    state
        .restic
        .run_redirected(
            &state.location,
            &["dump", "-a", "zip", &snapshot_id, &file.path],
            target_file,
            None,
        )
        .map_err(|err| err.to_string())?;
    Ok(target_file_name.to_string_lossy().to_string())
}

#[tauri::command(async)]
pub fn restore_file(
    snapshot_id: String,
    file: restic::File,
    original_location: bool,
    app_state: tauri::State<SharedAppState>,
    app_window: tauri::Window,
) -> Result<String, String> {
    let state = app_state.get()?;
    state.verify_restic_path()?;
    state.verify_location()?;
    state.verify_snapshot(&snapshot_id)?;
    if state
        .restic
        .restic_version()
        .as_ref()
        .is_some_and(|v| v < &Version::new(0, 16, 0))
    {
        return Err("A recuperação exige o Restic 0.16.0 ou mais recente".into());
    }
    let selection =
        recovery::Selection::new(&snapshot_id, &file.path, &file.name, file.type_ == "dir")?;
    let parent = if original_location {
        let paths = state
            .snapshot_paths
            .get(&snapshot_id)
            .ok_or("Os caminhos originais desta versão do backup não estão disponíveis")?;
        recovery::original_parent(&file.path, paths, recovery::Platform::current())?
    } else {
        let folder = app_window
            .dialog()
            .file()
            .set_title("Escolha a pasta para a cópia recuperada")
            .blocking_pick_folder()
            .and_then(|f| f.into_path().ok());
        let Some(folder) = folder else {
            return Ok(String::new());
        };
        folder
    };
    log::info!(
        "Recuperando '{}' da versão '{}' em '{}'",
        file.path,
        snapshot_id,
        parent.display()
    );
    let run_restic = |args: &[String]| {
        let args: Vec<_> = args.iter().map(String::as_str).collect();
        state.restic.run(&state.location, &args, None).map(|_| ())
    };
    let target = if original_location {
        recovery::recover_with_confirmation(
            &selection,
            &parent,
            |target| {
                let message = if selection.is_directory {
                    "A pasta será restaurada em:"
                } else {
                    "O arquivo será restaurado em:"
                };
                app_window
                    .dialog()
                    .message(format!("{message}\n\n{}", target.display()))
                    .title("Restaurar no local")
                    .kind(MessageDialogKind::Info)
                    .buttons(MessageDialogButtons::OkCancelCustom(
                        "OK".into(),
                        "Cancelar".into(),
                    ))
                    .parent(&app_window)
                    .blocking_show()
            },
            run_restic,
        )?
    } else {
        Some(recovery::recover(&selection, &parent, run_restic)?)
    };
    Ok(target
        .map(|path| path.to_string_lossy().into_owned())
        .unwrap_or_default())
}
