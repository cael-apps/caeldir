pub mod config;
pub mod html;
pub mod ipc;
pub mod scanner;
pub mod treemap;

use cael_core::AppMeta;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const META: AppMeta = AppMeta {
    display_name: "CaelDir",
    slug: "caeldir",
    winget_id: "Cael.CaelDir",
    repo_owner: "cael-apps",
    repo_slug: "caeldir",
    description: "Fast offline disk usage & directory tree analyzer",
    prog_id: "CaelDir.Folder",
    file_type_name: "Directory",
    file_extensions: &[],
    mime_types: &[],
    desktop_categories: "Utility;Filesystem;",
};
