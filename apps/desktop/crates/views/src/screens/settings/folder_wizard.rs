use std::collections::HashSet;
use std::path::{Path, PathBuf};

use gpui::accesskit::Role;
use gpui::prelude::*;
use gpui::{AnyElement, Context, PathPromptOptions, SharedString, Task, div, px};
use i18n::t;
use music::folders::{FolderNode, FolderSelection, FolderTree};
use ui::{ActiveTheme as _, Button, Checkbox, Modal, Radio, Text};

use super::SettingsView;

/// How tall the subfolder tree stands before it scrolls.
const TREE_HEIGHT: gpui::Pixels = px(260.);
/// How far each level of the tree steps in.
const INDENT: f32 = 20.;

/// The second step of adding a folder, after the system picker: whether the whole folder is
/// watched or only some of its subfolders, with a song count beside each.
pub(super) struct FolderWizard {
    root: PathBuf,
    /// The counted tree, `None` while the background count is still running.
    tree: Option<FolderTree>,
    /// Whether the count failed, so the dialog offers the whole folder only.
    failed: bool,
    /// True for "Choose subfolders", false for the whole folder.
    choosing: bool,
    /// The folders ticked in the tree. A folder is in here only when its whole subtree is.
    included: HashSet<PathBuf>,
    expanded: HashSet<PathBuf>,
    _count: Task<()>,
}

impl SettingsView {
    /// Step 1: the system folder picker. A pick opens the wizard's second step.
    pub(super) fn add_folder(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            let paths = match receiver.await {
                Ok(Ok(Some(paths))) => paths,
                Ok(Err(error)) => {
                    log::warn!("settings: cannot open the file dialog: {error:#}");
                    cx.update(|cx| {
                        state::Toasts::show(state::Outcome::Failed, "toast-file-dialog-failed", cx)
                    });
                    return;
                }
                _ => return,
            };
            let Some(root) = paths.into_iter().next() else {
                return;
            };
            this.update(cx, |this, cx| this.open_wizard(root, cx)).ok();
        })
        .detach();
    }

    /// Opens step 2 for `root` and starts counting its songs in the background.
    fn open_wizard(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        let count = state::folder_tree(root.clone(), cx);
        let task = cx.spawn(async move |this, cx| {
            let tree = count.await;
            this.update(cx, |this, cx| {
                if let Some(wizard) = this.wizard.as_mut() {
                    match tree {
                        Ok(tree) => {
                            wizard.expanded.insert(tree.root.path.clone());
                            wizard.tree = Some(tree);
                        }
                        Err(error) => {
                            log::warn!("settings: cannot count the folder: {error:#}");
                            wizard.failed = true;
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        });
        self.wizard = Some(FolderWizard {
            root,
            tree: None,
            failed: false,
            choosing: false,
            included: HashSet::new(),
            expanded: HashSet::new(),
            _count: task,
        });
        cx.notify();
    }

    /// Closes the wizard without adding anything. Returns false when it was not up.
    pub(super) fn close_wizard(&mut self, cx: &mut Context<Self>) -> bool {
        let was = self.wizard.take().is_some();
        if was {
            cx.notify();
        }
        was
    }

    /// Adds the folder the way the wizard's choice says and closes it.
    fn commit_wizard(&mut self, cx: &mut Context<Self>) {
        let Some(wizard) = self.wizard.take() else {
            return;
        };
        let selection = wizard.selection();
        self.session.update(cx, |session, cx| {
            session.add_local_folder_selected(wizard.root, selection, cx)
        });
        cx.notify();
    }

    /// The wizard's dialog: whole folder or a tree of subfolders, the count of what will be
    /// added, and Back and Add.
    pub(super) fn wizard_modal(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let wizard = self.wizard.as_ref()?;
        let theme = *cx.theme();
        let songs = wizard.songs();
        let loading = wizard.tree.is_none() && !wizard.failed;
        let choosing = wizard.choosing;

        let option = |id: &'static str, label: SharedString, detail: SharedString, on: bool| {
            div()
                .id(id)
                .role(Role::RadioButton)
                .aria_label(label.clone())
                .flex()
                .items_start()
                .gap_3()
                .p_2()
                .rounded(theme.radius)
                .cursor_pointer()
                .child(Radio::new(SharedString::from(format!("{id}-mark")), on).silent())
                .child(
                    div().flex().flex_col().child(div().child(label)).child(
                        div()
                            .text_size(theme.text(Text::Small))
                            .text_color(theme.muted_foreground)
                            .child(detail),
                    ),
                )
        };

        let tree = (choosing)
            .then(|| match (&wizard.tree, wizard.failed) {
                (Some(tree), _) => {
                    let mut rows = Vec::new();
                    wizard.rows(&tree.root, 0, &mut rows, cx);
                    div()
                        .id("wizard-tree")
                        .role(Role::Tree)
                        .aria_label(t!("wizard-folder-tree"))
                        .max_h(TREE_HEIGHT)
                        .overflow_y_scroll()
                        .flex()
                        .flex_col()
                        .children(rows)
                        .into_any_element()
                }
                _ => div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_color(theme.muted_foreground)
                    .child(ui::Spinner::new("wizard-tree-loading"))
                    .child(t!("wizard-folder-counting"))
                    .into_any_element(),
            })
            .map(|tree| div().mt_2().child(tree));

        Some(
            Modal::new("wizard-folder", t!("wizard-folder-title"))
                .w(px(480.))
                .close_button()
                .detail(SharedString::from(wizard.root.display().to_string()))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .child(
                            option(
                                "wizard-whole",
                                t!("wizard-folder-whole"),
                                t!("wizard-folder-whole-detail"),
                                !choosing,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(wizard) = this.wizard.as_mut() {
                                    wizard.choosing = false;
                                }
                                cx.notify();
                            })),
                        )
                        .child(
                            option(
                                "wizard-choose",
                                t!("wizard-folder-choose"),
                                t!("wizard-folder-choose-detail"),
                                choosing,
                            )
                            .when(wizard.failed, |this| this.opacity(0.5))
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(wizard) = this.wizard.as_mut().filter(|w| !w.failed) {
                                    wizard.choosing = true;
                                }
                                cx.notify();
                            })),
                        )
                        .children(tree),
                )
                .child(
                    div()
                        .id("wizard-count")
                        .mt_3()
                        .flex()
                        .items_center()
                        .gap_2()
                        .text_color(theme.muted_foreground)
                        .when(loading, |row| {
                            row.child(ui::Spinner::new("wizard-count-loading"))
                        })
                        .child(match loading {
                            true => t!("wizard-folder-counting"),
                            false => t!("wizard-folder-songs", count = songs),
                        }),
                )
                .action(
                    Button::new("wizard-back")
                        .ghost()
                        .icon("icons/chevron-left.svg")
                        .label(t!("wizard-folder-back"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.close_wizard(cx);
                            this.add_folder(cx);
                        })),
                )
                .action(
                    Button::new("wizard-add")
                        .primary()
                        .icon("icons/folder-plus.svg")
                        .label(t!("wizard-folder-add"))
                        .disabled(loading || songs == 0)
                        .on_click(cx.listener(|this, _, _, cx| this.commit_wizard(cx))),
                )
                .on_dismiss(cx.listener(|this, _, _, cx| {
                    this.close_wizard(cx);
                }))
                .into_any_element(),
        )
    }

    /// Ticks or unticks one folder of the wizard's tree with everything below it.
    fn toggle_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(wizard) = self.wizard.as_mut() {
            wizard.toggle(path);
        }
        cx.notify();
    }

    /// Opens or closes one folder of the wizard's tree.
    fn expand_folder(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(wizard) = self.wizard.as_mut()
            && !wizard.expanded.remove(path)
        {
            wizard.expanded.insert(path.to_path_buf());
        }
        cx.notify();
    }
}

impl FolderWizard {
    /// What the dialog's choice amounts to for the scanner.
    fn selection(&self) -> FolderSelection {
        match (&self.tree, self.choosing) {
            (Some(tree), true) => FolderSelection::Only(chosen(&tree.root, &self.included)),
            _ => FolderSelection::Whole,
        }
    }

    /// How many songs the footer promises.
    fn songs(&self) -> usize {
        self.tree
            .as_ref()
            .map_or(0, |tree| tree.songs(&self.selection()))
    }

    /// Ticking a folder ticks its whole subtree, and unticking one unticks it and every folder
    /// above it, since those no longer have their whole subtree.
    fn toggle(&mut self, path: &Path) {
        let Some(tree) = self.tree.as_ref() else {
            return;
        };
        let on = !self.included.contains(path);
        let mut trail = Vec::new();
        let Some(node) = find(&tree.root, path, &mut trail) else {
            return;
        };
        let mut subtree = Vec::new();
        paths(node, &mut subtree);
        for below in subtree {
            match on {
                true => self.included.insert(below),
                false => self.included.remove(&below),
            };
        }
        for above in trail {
            self.included.remove(&above);
        }
    }

    /// Pushes the visible rows of `node` and, while it is open, of everything below it.
    fn rows(
        &self,
        node: &FolderNode,
        depth: usize,
        out: &mut Vec<AnyElement>,
        cx: &mut Context<SettingsView>,
    ) {
        let theme = *cx.theme();
        let open = self.expanded.contains(&node.path);
        let branch = !node.children.is_empty();
        let path = node.path.clone();
        let toggle = path.clone();
        let name = SharedString::from(node.name.clone());
        out.push(
            div()
                .id(SharedString::from(format!(
                    "wizard-row-{}",
                    node.path.display()
                )))
                .role(Role::TreeItem)
                .aria_label(name.clone())
                .flex()
                .items_center()
                .gap_1()
                .h(theme.metrics.control_small)
                .pl(px(INDENT * depth as f32))
                .child(match branch {
                    true => Button::new(SharedString::from(format!(
                        "wizard-open-{}",
                        node.path.display()
                    )))
                    .ghost()
                    .icon(match open {
                        true => "icons/chevron-down.svg",
                        false => "icons/chevron-right.svg",
                    })
                    .size_6()
                    .px_0()
                    .tint(theme.muted_foreground)
                    .on_click(cx.listener(move |this, _, _, cx| this.expand_folder(&path, cx)))
                    .into_any_element(),
                    false => div().size_6().into_any_element(),
                })
                .child(
                    Checkbox::new(
                        SharedString::from(format!("wizard-pick-{}", node.path.display())),
                        self.included.contains(&node.path),
                    )
                    .label(name)
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_folder(&toggle, cx))),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .text_size(theme.text(Text::Small))
                        .text_color(theme.muted_foreground)
                        .child(t!("wizard-folder-count", count = node.songs)),
                )
                .into_any_element(),
        );
        if open {
            for child in &node.children {
                self.rows(child, depth + 1, out, cx);
            }
        }
    }
}

/// Every path of `node` and below it.
fn paths(node: &FolderNode, out: &mut Vec<PathBuf>) {
    out.push(node.path.clone());
    for child in &node.children {
        paths(child, out);
    }
}

/// The node at `path` and, in `trail`, the paths of every folder above it.
fn find<'a>(node: &'a FolderNode, path: &Path, trail: &mut Vec<PathBuf>) -> Option<&'a FolderNode> {
    if node.path == path {
        return Some(node);
    }
    trail.push(node.path.clone());
    for child in &node.children {
        if let Some(found) = find(child, path, trail) {
            return Some(found);
        }
    }
    trail.pop();
    None
}

/// The folders to hand the scanner: a ticked folder stands for its whole subtree, and a folder
/// that is not ticked is replaced by whichever of its children are.
fn chosen(node: &FolderNode, included: &HashSet<PathBuf>) -> Vec<PathBuf> {
    match included.contains(&node.path) {
        true => vec![node.path.clone()],
        false => node
            .children
            .iter()
            .flat_map(|child| chosen(child, included))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(path: &str, children: Vec<FolderNode>) -> FolderNode {
        FolderNode {
            path: PathBuf::from(path),
            name: path.rsplit('/').next().unwrap().to_string(),
            own: 1,
            songs: 1,
            children,
        }
    }

    fn wizard() -> FolderWizard {
        let root = node(
            "/m",
            vec![
                node("/m/a", vec![node("/m/a/x", vec![]), node("/m/a/y", vec![])]),
                node("/m/b", vec![]),
            ],
        );
        FolderWizard {
            root: PathBuf::from("/m"),
            tree: Some(FolderTree {
                root,
                truncated: false,
            }),
            failed: false,
            choosing: true,
            included: HashSet::new(),
            expanded: HashSet::new(),
            _count: Task::ready(()),
        }
    }

    #[test]
    fn ticking_a_folder_takes_its_subtree() {
        let mut wizard = wizard();
        wizard.toggle(Path::new("/m/a"));
        assert_eq!(
            wizard.selection(),
            FolderSelection::Only(vec![PathBuf::from("/m/a")])
        );
    }

    #[test]
    fn unticking_a_child_lists_its_siblings_instead_of_the_parent() {
        let mut wizard = wizard();
        wizard.toggle(Path::new("/m"));
        wizard.toggle(Path::new("/m/a/x"));
        assert_eq!(
            wizard.selection(),
            FolderSelection::Only(vec![PathBuf::from("/m/a/y"), PathBuf::from("/m/b")])
        );
    }

    #[test]
    fn whole_folder_ignores_the_ticks() {
        let mut wizard = wizard();
        wizard.toggle(Path::new("/m/b"));
        wizard.choosing = false;
        assert_eq!(wizard.selection(), FolderSelection::Whole);
    }
}
