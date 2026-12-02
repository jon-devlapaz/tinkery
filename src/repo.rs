//! The Git repository Tinkery was started in, found by looking for `.git` from the launch folder
//! upward. Finding one runs no `git` command and opens nothing inside the repository: it only
//! names where the operator is, never what a goal is about, and grants nothing. Only
//! [`Repo::create`], on the operator's own keystroke, runs `git init`; it never commits.

use std::path::{Path, PathBuf};

/// A repository root: the nearest folder at or above the launch folder that holds `.git`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Repo {
    root: PathBuf,
}

impl Repo {
    /// The repository enclosing `start`, or `None` outside one. A `.git` folder or file (as in
    /// a worktree) counts; its contents are never read. `start` should be absolute.
    pub fn enclosing(start: &Path) -> Option<Self> {
        start
            .ancestors()
            .find(|dir| dir.join(".git").symlink_metadata().is_ok())
            .map(|root| Self {
                root: root.to_path_buf(),
            })
    }

    /// Make `folder` a new, empty Git repository with `git init`. Refuses a folder that is
    /// already inside one. Writes nothing but what `git init` writes; commits nothing.
    pub fn create(folder: &Path) -> Result<Self, String> {
        // A bare repository has no `.git`, so only Git itself can say the folder is inside one.
        let inside = std::process::Command::new("git")
            .args(["rev-parse", "--git-dir"])
            .current_dir(folder)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .is_ok_and(|output| output.status.success());
        if inside || Self::enclosing(folder).is_some() {
            return Err(format!("{} is already in a Git project.", folder.display()));
        }
        let output = std::process::Command::new("git")
            .args(["init", "--quiet"])
            .current_dir(folder)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .output()
            .map_err(|e| format!("git init could not run: {e}"))?;
        if !output.status.success() {
            let error = String::from_utf8_lossy(&output.stderr);
            return Err(format!("git init failed: {}", error.trim()));
        }
        Self::enclosing(folder).ok_or_else(|| "git init made no .git folder.".into())
    }

    /// The root's absolute path, as found.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The root folder's name, for display (`made in tinkery`). Unprintable names show lossily.
    pub fn name(&self) -> String {
        self.root.file_name().map_or_else(
            || self.root.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_nearest_root_from_a_nested_folder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("TEST-repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("a/b")).unwrap();
        let repo = Repo::enclosing(&root.join("a/b")).unwrap();
        assert_eq!(repo.root(), root);
        assert_eq!(repo.name(), "TEST-repo");
    }

    #[test]
    fn create_refuses_a_folder_already_in_a_project() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("TEST-repo");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("inner")).unwrap();
        let refused = Repo::create(&root.join("inner")).unwrap_err();
        assert!(refused.contains("already in a Git project"), "{refused}");
        assert!(!root.join("inner/.git").exists());
    }

    #[test]
    fn create_refuses_a_bare_repository_and_its_folders() {
        let dir = tempfile::tempdir().unwrap();
        let bare = dir.path().join("TEST-bare.git");
        let made = std::process::Command::new("git")
            .args(["init", "--quiet", "--bare"])
            .arg(&bare)
            .status()
            .unwrap();
        assert!(made.success());
        for folder in [bare.clone(), bare.join("refs")] {
            let refused = Repo::create(&folder).unwrap_err();
            assert!(refused.contains("already in a Git project"), "{refused}");
            assert!(!folder.join(".git").exists());
        }
    }

    #[test]
    fn a_git_file_counts_as_a_worktree_root() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("TEST-worktree");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join(".git"), "gitdir: /TEST/elsewhere\n").unwrap();
        assert_eq!(Repo::enclosing(&root).unwrap().root(), root);
    }

    #[test]
    fn outside_a_repository_there_is_none() {
        let dir = tempfile::tempdir().unwrap();
        let plain = dir.path().join("TEST-plain");
        std::fs::create_dir_all(&plain).unwrap();
        // The temp folder itself must not sit in a repository for this check to mean anything.
        if Repo::enclosing(dir.path()).is_none() {
            assert_eq!(Repo::enclosing(&plain), None);
        }
    }
}
