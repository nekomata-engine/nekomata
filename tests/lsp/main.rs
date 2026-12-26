//! `nekomata lsp` through its messages, as a code editor uses it. Each
//! feature has a file here; [`client`] is the code editor's side.

#[path = "../binary/mod.rs"]
mod binary;
mod check_on_save;
mod client;
mod colors;
mod completion;
mod open_in_tools;
mod pictures;
mod running_games;
