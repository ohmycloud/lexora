//! Explicit file export/import actions, invoked only by a user action.

pub(crate) async fn export(name: &str, json: &str) -> Result<bool, String> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::web_storage::download(name, json)?;
        Ok(true)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use nsh_core::{
            element::pick_save_path,
            file_dialog::{FileFilter, SaveDialog},
        };
        let Some(path) = pick_save_path(
            SaveDialog::new()
                .file_name(name)
                .filter(FileFilter::new("JSON 备份", ["json"])),
        )
        .await?
        else {
            return Ok(false);
        };
        lexora_storage::write_atomic(&path, json.as_bytes()).map_err(|e| e.to_string())?;
        Ok(true)
    }
}

pub(crate) async fn pick_backup() -> Result<Option<String>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        crate::web_storage::pick_backup().await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use nsh_core::{
            element::pick_paths,
            file_dialog::{FileFilter, OpenDialog},
        };
        let Some(paths) =
            pick_paths(OpenDialog::files().filter(FileFilter::new("Lexora 备份", ["json"])))
                .await?
        else {
            return Ok(None);
        };
        let Some(path) = paths.first() else {
            return Ok(None);
        };
        if std::fs::metadata(path).map_err(|e| e.to_string())?.len() > 64 * 1024 * 1024 {
            return Err("备份不能超过 64 MiB".into());
        }
        std::fs::read_to_string(path)
            .map(Some)
            .map_err(|e| e.to_string())
    }
}
