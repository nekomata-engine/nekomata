//! Which **project** a file belongs to.

use std::path::{Path, PathBuf};

/// A project the server works on: a folder with both `main.lua` and
/// `meta/nekomata.lua`. A `main.lua` alone may be a LÖVE project's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Project {
    root: PathBuf,
}

impl Project {
    /// The project of the file at `path`: the nearest one above it. `None`
    /// for a file outside one, such as a single-file game.
    pub(super) fn of(path: &Path) -> Option<Self> {
        path.ancestors()
            .skip(1)
            .find(|dir| {
                dir.join("main.lua").is_file() && dir.join("meta").join("nekomata.lua").is_file()
            })
            .map(|root| Self {
                root: root.to_path_buf(),
            })
    }

    /// The folder, spelled as the code editor spells it.
    pub(super) fn root(&self) -> &Path {
        &self.root
    }

    pub(super) fn main_script(&self) -> PathBuf {
        self.root.join("main.lua")
    }
}
