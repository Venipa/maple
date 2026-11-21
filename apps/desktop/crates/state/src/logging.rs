use std::path::PathBuf;

const FILE: &str = "maple.log";

/// The file the running Maple appends its log to, `maple.log` under the platform's
/// state folder, or the cache folder where the platform has none. `None` when neither is known.
pub fn log_file() -> Option<PathBuf> {
    let root = dirs::state_dir().or_else(dirs::cache_dir)?;

    Some(root.join(storage::app_dir_name()).join(FILE))
}
