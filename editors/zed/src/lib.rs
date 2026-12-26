//! Nekomata's **editor plug-in** for Zed: it finds the engine and starts
//! `nekomata lsp`, which does the rest (ADR 0042).

use zed_extension_api::{
    self as zed, LanguageServerId, Result, Worktree, process, serde_json, settings::LspSettings,
};

const INSTALL_URL: &str = "https://github.com/nekomata-engine/nekomata#install";

struct Nekomata;

impl zed::Extension for Nekomata {
    fn new() -> Self {
        Self
    }

    fn language_server_command(
        &mut self,
        id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<zed::Command> {
        let settings = settings(id, worktree)?;
        // Not Zed's own `binary.path`: Zed starts that one itself, without
        // asking the plug-in, so an engine too old would fail unexplained.
        let engine = match settings["path"].as_str() {
            Some(path) => path.to_owned(),
            None => worktree.which("nekomata").ok_or_else(|| {
                format!(
                    "The nekomata engine isn't on your PATH. Install it: {INSTALL_URL}\n\
                     If it's somewhere else, set lsp.nekomata.settings.path in Zed's settings."
                )
            })?,
        };
        has_lsp(&engine)?;
        Ok(zed::Command {
            command: engine,
            args: vec!["lsp".into()],
            env: worktree.shell_env(),
        })
    }

    /// Zed can draw the pictures of the project's images.
    fn language_server_initialization_options(
        &mut self,
        _id: &LanguageServerId,
        _worktree: &Worktree,
    ) -> Result<Option<serde_json::Value>> {
        Ok(Some(serde_json::json!({ "pictures": true })))
    }

    /// Zed sends this when the server starts and when the settings change.
    fn language_server_workspace_configuration(
        &mut self,
        id: &LanguageServerId,
        worktree: &Worktree,
    ) -> Result<Option<serde_json::Value>> {
        // The server keeps the last value it got, so a setting the user
        // removed is sent as its default.
        let check_on_save = settings(id, worktree)?["checkOnSave"]
            .as_bool()
            .unwrap_or(true);
        Ok(Some(serde_json::json!({
            "nekomata": { "checkOnSave": check_on_save }
        })))
    }
}

/// The user's `lsp.nekomata.settings`, null when there are none.
fn settings(id: &LanguageServerId, worktree: &Worktree) -> Result<serde_json::Value> {
    let settings = LspSettings::for_worktree(id.as_ref(), worktree)?.settings;
    Ok(settings.unwrap_or_default())
}

/// Fails, saying what to do, unless `engine` runs and has the `lsp` command.
fn has_lsp(engine: &str) -> Result<()> {
    let help = process::Command::new(engine)
        .args(["lsp", "--help"])
        .output()
        .map_err(|error| {
            format!("Couldn't run nekomata at {engine}: {error}\nInstall it: {INSTALL_URL}")
        })?;
    if help.status == Some(0) {
        Ok(())
    } else {
        Err(format!(
            "The nekomata engine at {engine} is too old for this plug-in: it has no `lsp` command.\n\
             Install a newer one: {INSTALL_URL}"
        ))
    }
}

zed::register_extension!(Nekomata);
