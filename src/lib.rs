pub mod config;
pub mod html;
pub mod i18n;
pub mod ipc;
pub mod scanner;
pub mod treemap;

use cael_core::AppMeta;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const META: AppMeta = AppMeta {
    display_name: "CaelDIR",
    slug: "caeldir",
    winget_id: "Cael.CaelDIR",
    repo_owner: "cael-apps",
    repo_slug: "caeldir",
    description: "Fast, offline disk usage analyzer with interactive treemap, expandable folder tree, and extension breakdown.",
    prog_id: "CaelDIR.Folder",
    file_type_name: "Directory",
    file_extensions: &[],
    mime_types: &[],
    desktop_categories: "Utility;Filesystem;",
};
