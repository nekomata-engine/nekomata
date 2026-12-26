//! Opening an instrument, song or animation file in its **tools window**
//! tab: a code action on those files, whose command starts a
//! `nekomata tools` on the file. It's a new window each time.

use std::path::Path;
use std::process::{Command, Stdio};

use gen_lsp_types as lt;

use super::documents::Documents;
use super::uri;
use crate::tools::EditorFile;

/// Takes the file's URI.
const OPEN_IN_TOOLS: &str = "nekomata.openInToolsWindow";

pub(super) fn capability() -> Option<lt::CodeActionProvider> {
    Some(true.into())
}

/// The commands the actions run, which the code editor sends back to
/// [`execute`].
pub(super) fn command_capability() -> Option<lt::ExecuteCommandOptions> {
    Some(lt::ExecuteCommandOptions {
        commands: vec![OPEN_IN_TOOLS.into()],
        ..Default::default()
    })
}

pub(super) fn answer(
    documents: &Documents,
    params: &lt::CodeActionParams,
) -> Option<Vec<lt::CodeActionResponse>> {
    // Asked for one kind, such as the fixes to run on a save: this is of
    // none, and must never run unasked.
    let only = params.context.only.as_deref().unwrap_or_default();
    if !only.is_empty() && !only.contains(&lt::CodeActionKind::Empty) {
        return None;
    }
    let uri = &params.text_document.uri;
    documents.in_project(uri)?;
    EditorFile::at(&uri::to_path(uri)?)?;
    let title = "Open in the tools window";
    let command = lt::Command::new(
        title.into(),
        None,
        OPEN_IN_TOOLS.into(),
        Some(vec![uri.0.clone().into()]),
    );
    let action = lt::CodeAction {
        title: title.into(),
        command: Some(command),
        ..Default::default()
    };
    Some(vec![action.into()])
}

/// Runs a command of [`command_capability`] with the engine at `nekomata`,
/// or says why it can't.
pub(super) fn execute(nekomata: &Path, params: &lt::ExecuteCommandParams) -> Result<(), String> {
    if params.command != OPEN_IN_TOOLS {
        return Err(format!("nekomata has no command {}", params.command));
    }
    let file = params.arguments.as_deref().and_then(<[_]>::first);
    let Some(file) = file.and_then(|uri| uri.as_str()) else {
        return Err(format!("{OPEN_IN_TOOLS} needs the file to open"));
    };
    let path = uri::to_path(&file.to_string().into())
        .filter(|path| EditorFile::at(path).is_some())
        .ok_or_else(|| format!("{file} isn't an instrument, song or animation file"))?;
    start_tools(nekomata, &path)
        .map_err(|e| format!("nekomata couldn't start the tools window: {e}"))
}

/// Starts a tools window on `path` that stays open when the server ends.
fn start_tools(nekomata: &Path, path: &Path) -> std::io::Result<()> {
    let mut command = Command::new(nekomata);
    command
        .arg("tools")
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Closing the terminal Neovim runs in ends its group's processes.
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // A code editor has no console, and `nekomata` would open one.
        command.creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        keep_own_streams();
    }
    let mut child = command.spawn()?;
    // On Unix an ended process stays listed until someone waits for it.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Keeps the server's connection out of the processes it starts. A tools
/// window that outlives the server would hold it open, and the code editor
/// may wait for it to close.
#[cfg(windows)]
fn keep_own_streams() {
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Foundation::{HANDLE_FLAG_INHERIT, SetHandleInformation};
    for handle in [
        std::io::stdin().as_raw_handle(),
        std::io::stdout().as_raw_handle(),
        std::io::stderr().as_raw_handle(),
    ] {
        // SAFETY: the handles are this process's own and stay open. One
        // that isn't there only makes the call fail.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT, 0) };
    }
}
