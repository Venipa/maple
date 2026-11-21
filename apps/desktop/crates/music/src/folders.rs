//! What the add-folder wizard reads off a folder before it is added: a tree of the subfolders
//! that hold audio, with their song counts, and which of them a chosen selection scans.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

/// How many folders a tree count visits before it stops, so a pick of a whole drive answers
/// quickly with partial counts rather than walking for minutes.
pub const MAX_FOLDERS: usize = 20_000;

const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "m4a", "mp4", "aac", "ogg", "oga", "opus", "wav", "aiff", "aif", "aifc", "wv",
    "ape", "webm", "mka",
];

/// What of a local root the library scans: all of it, new subfolders included, or only the
/// listed subfolders, each with everything below it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum FolderSelection {
    #[default]
    Whole,
    Only(Vec<PathBuf>),
}

/// One folder in the wizard's tree. Only subfolders with audio somewhere below them are kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderNode {
    pub path: PathBuf,
    pub name: String,
    /// Audio files directly inside.
    pub own: usize,
    /// Audio files in the whole subtree, `own` included.
    pub songs: usize,
    /// Sorted by name.
    pub children: Vec<FolderNode>,
}

/// A counted folder tree. `truncated` says the walk hit [`MAX_FOLDERS`], so counts are partial.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FolderTree {
    pub root: FolderNode,
    pub truncated: bool,
}

impl FolderTree {
    /// Counts the folder tree under `root`. It blocks on the disk, so it belongs on a blocking
    /// thread.
    pub fn count(root: &Path) -> Self {
        Self::count_capped(root, MAX_FOLDERS)
    }

    fn count_capped(root: &Path, cap: usize) -> Self {
        let mut budget = cap;
        let root = count_folder(root, &mut budget);
        Self {
            root,
            truncated: budget == 0,
        }
    }

    /// How many songs `selection` would add, as the tree counted them.
    pub fn songs(&self, selection: &FolderSelection) -> usize {
        scan_paths(&self.root.path, selection)
            .iter()
            .filter_map(|path| self.root.find(path))
            .map(|node| node.songs)
            .sum()
    }
}

impl FolderNode {
    /// The node at `path`, at any depth below this one.
    pub fn find(&self, path: &Path) -> Option<&FolderNode> {
        if self.path == path {
            return Some(self);
        }
        self.children
            .iter()
            .find(|child| path.starts_with(&child.path))?
            .find(path)
    }
}

/// The folders a scan of `root` walks for `selection`: the root itself for the whole of it, or
/// the chosen subfolders that sit inside it, without one inside another, in sorted order.
pub fn scan_paths(root: &Path, selection: &FolderSelection) -> Vec<PathBuf> {
    let FolderSelection::Only(chosen) = selection else {
        return vec![root.to_path_buf()];
    };
    let mut inside: Vec<&PathBuf> = chosen.iter().filter(|p| p.starts_with(root)).collect();
    inside.sort();
    let mut kept: Vec<PathBuf> = Vec::new();
    for path in inside {
        if !kept.iter().any(|outer| path.starts_with(outer)) {
            kept.push(path.clone());
        }
    }
    kept
}

/// Whether a path is a file the local library reads: one of the audio extensions, and not a
/// macOS `._` resource fork.
pub fn is_audio_file(path: &Path) -> bool {
    if path
        .file_name()
        .is_some_and(|name| name.as_encoded_bytes().starts_with(b"._"))
    {
        return false;
    }
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| {
            AUDIO_EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str())
        })
}

/// Counts one folder and its subfolders while `budget` lasts. Symlinked folders are not
/// followed, so a link loop cannot run the walk in circles.
fn count_folder(dir: &Path, budget: &mut usize) -> FolderNode {
    let mut node = FolderNode {
        path: dir.to_path_buf(),
        name: dir
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| dir.display().to_string()),
        own: 0,
        songs: 0,
        children: Vec::new(),
    };
    *budget = budget.saturating_sub(1);
    let Ok(read) = std::fs::read_dir(dir) else {
        return node;
    };
    let mut folders = Vec::new();
    for entry in read.filter_map(Result::ok) {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            folders.push(path);
        } else if is_audio_file(&path) {
            node.own += 1;
        }
    }
    folders.sort();
    node.songs = node.own;
    for folder in folders {
        if *budget == 0 {
            break;
        }
        let child = count_folder(&folder, budget);
        if child.songs > 0 {
            node.songs += child.songs;
            node.children.push(child);
        }
    }
    node
}

#[cfg(test)]
mod tests {
    use super::*;

    /// root/a.mp3, root/Artist/Album/{1.flac,2.MP3,cover.jpg}, root/Artist/single.ogg,
    /// root/Empty/notes.txt, root/Other/x.opus
    fn fixture() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        for file in [
            "a.mp3",
            "Artist/Album/1.flac",
            "Artist/Album/2.MP3",
            "Artist/Album/cover.jpg",
            "Artist/Album/._2.mp3",
            "Artist/single.ogg",
            "Empty/notes.txt",
            "Other/x.opus",
        ] {
            let path = root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, b"").unwrap();
        }
        dir
    }

    #[test]
    fn counts_audio_files_through_the_tree() {
        let dir = fixture();
        let tree = FolderTree::count(dir.path());
        assert!(!tree.truncated);
        let root = &tree.root;
        assert_eq!((root.own, root.songs), (1, 5));
        let names: Vec<&str> = root.children.iter().map(|c| c.name.as_str()).collect();
        // the folder without audio is left out
        assert_eq!(names, ["Artist", "Other"]);
        let artist = &root.children[0];
        assert_eq!((artist.own, artist.songs), (1, 3));
        let album = root.find(&dir.path().join("Artist/Album")).unwrap();
        assert_eq!((album.own, album.songs, album.children.len()), (2, 2, 0));
    }

    #[test]
    fn a_capped_walk_says_so() {
        let dir = fixture();
        let tree = FolderTree::count_capped(dir.path(), 2);
        assert!(tree.truncated);
        assert!(tree.root.songs < 5);
    }

    #[test]
    fn the_whole_root_scans_the_root() {
        let root = Path::new("/music");
        assert_eq!(scan_paths(root, &FolderSelection::Whole), [root]);
    }

    #[test]
    fn chosen_subfolders_scan_without_nesting_or_strays() {
        let root = Path::new("/music");
        let selection = FolderSelection::Only(vec![
            "/music/b/inner".into(),
            "/music/b".into(),
            "/elsewhere/c".into(),
            "/music/a".into(),
            "/music/a".into(),
        ]);
        assert_eq!(
            scan_paths(root, &selection),
            [PathBuf::from("/music/a"), PathBuf::from("/music/b")]
        );
        assert!(scan_paths(root, &FolderSelection::Only(Vec::new())).is_empty());
    }

    #[test]
    fn counts_the_songs_a_selection_adds() {
        let dir = fixture();
        let tree = FolderTree::count(dir.path());
        assert_eq!(tree.songs(&FolderSelection::Whole), 5);
        let only = FolderSelection::Only(vec![
            dir.path().join("Artist/Album"),
            dir.path().join("Other"),
        ]);
        assert_eq!(tree.songs(&only), 3);
        let nested = FolderSelection::Only(vec![
            dir.path().join("Artist"),
            dir.path().join("Artist/Album"),
        ]);
        assert_eq!(tree.songs(&nested), 3);
    }
}
