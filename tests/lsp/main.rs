//! `nekomata lsp` through its messages, as a code editor uses it. Each
//! feature has a file here; [`client`] is the code editor's side.

mod check_on_save;
mod client;
mod colors;
mod completion;
mod running_games;
