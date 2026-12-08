//! Each operation stays inside the opened project directories. A page appears whole,
//! survives a retry, and never replaces an existing page with different words.

use super::Listing;
use rustix::fs::{self, AtFlags, Dir, Mode, OFlags};
use rustix::io::Errno;
use std::{
    fs::File,
    io::{self, ErrorKind, Read, Write},
    path::Path,
};

pub(super) const PAGE_LIMIT: u64 = 16 * 1024 * 1024;
const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::NOFOLLOW)
    .union(OFlags::CLOEXEC);

pub(super) fn open_project(path: &Path) -> io::Result<File> {
    Ok(fs::open(path, DIRECTORY, Mode::empty())?.into())
}

pub(super) fn descend(project: &File, names: &[&str], create: bool) -> io::Result<Option<File>> {
    let mut directory = project.try_clone()?;
    for &name in names {
        if create {
            match fs::mkdirat(&directory, name, Mode::RWXU) {
                Ok(()) | Err(Errno::EXIST) => {}
                Err(error) => return Err(error.into()),
            }
        }
        let child = match fs::openat(&directory, name, DIRECTORY, Mode::empty()) {
            Ok(child) => child,
            Err(Errno::NOENT) if !create => return Ok(None),
            Err(error) => return Err(error.into()),
        };
        if create {
            directory.sync_all()?;
        }
        directory = child.into();
    }
    Ok(Some(directory))
}

pub(super) fn listed_spelling(directory: &File, name: &str) -> io::Result<bool> {
    for entry in Dir::read_from(directory)? {
        if entry?.file_name().to_bytes() == name.as_bytes() {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn names(directory: &File, folders_only: bool) -> io::Result<Listing<String>> {
    let mut names = Listing::empty();
    for item in Dir::read_from(directory)? {
        let item = item?;
        let name = item.file_name();
        let bytes = name.to_bytes();
        if bytes.starts_with(b".") {
            continue;
        }
        if folders_only {
            match fs::statat(directory, name, AtFlags::SYMLINK_NOFOLLOW)
                .map(|stat| fs::FileType::from_raw_mode(stat.st_mode))
            {
                Ok(fs::FileType::RegularFile) => continue,
                Ok(fs::FileType::Directory) => {}
                _ => {
                    names.unreadable += 1;
                    continue;
                }
            }
        } else if !bytes.ends_with(b".md")
            || ![&b"thought-"[..], b"decision-", b"goal-"]
                .iter()
                .any(|kind| bytes.starts_with(kind))
        {
            continue;
        }
        match name.to_str() {
            Ok(name) => names.items.push(name.to_owned()),
            Err(_) => names.unreadable += 1,
        }
    }
    names.items.sort();
    Ok(names)
}

pub(super) fn read_page(directory: &File, name: &str) -> io::Result<String> {
    let file = File::from(fs::openat(
        directory,
        name,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )?);
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("A Think page must be a regular file."));
    }
    let mut page = String::new();
    file.take(PAGE_LIMIT + 1).read_to_string(&mut page)?;
    if page.len() as u64 > PAGE_LIMIT {
        return Err(io::Error::other("A Think page exceeds 16 MiB."));
    }
    Ok(page)
}

/// Publish a whole page. The answer says whether this call created it.
pub(super) fn publish(directory: &File, name: &str, page: &str) -> io::Result<bool> {
    if page.len() as u64 > PAGE_LIMIT {
        return Err(io::Error::other("A Think page exceeds 16 MiB."));
    }
    let mut random = [0; 16];
    crate::regular_file::random(&mut random)?;
    let temporary = format!(".pending-{:032x}", u128::from_be_bytes(random));
    let mut file = File::from(fs::openat(
        directory,
        temporary.as_str(),
        OFlags::CREATE | OFlags::EXCL | OFlags::WRONLY | OFlags::CLOEXEC,
        Mode::RUSR | Mode::WUSR,
    )?);
    let result = (|| {
        file.write_all(page.as_bytes())?;
        file.sync_all()?;
        match fs::linkat(
            directory,
            temporary.as_str(),
            directory,
            name,
            AtFlags::empty(),
        ) {
            Ok(()) => Ok(true),
            // The same page saved again keeps the first one and its stamp.
            Err(Errno::EXIST)
                if super::undated(&read_page(directory, name)?).1 == super::undated(page).1 =>
            {
                Ok(false)
            }
            Err(Errno::EXIST) => Err(io::Error::new(
                ErrorKind::AlreadyExists,
                "A different Think page already has this identity. The existing page was kept.",
            )),
            Err(error) => Err(error.into()),
        }
    })();
    // A crash can leave a private, hidden staging file. It is never a garden entry.
    let cleanup = fs::unlinkat(directory, temporary.as_str(), AtFlags::empty());
    let created = result?;
    cleanup?;
    directory.sync_all()?;
    Ok(created)
}

pub(super) fn withdraw(directory: &File, name: &str) -> io::Result<()> {
    fs::unlinkat(directory, name, AtFlags::empty())?;
    directory.sync_all()
}

/// Move `name` from one garden folder to another as the same file. The target is made durable
/// before the source goes, so a crash leaves the page in both, never in neither. A target that is
/// already this same file finishes an interrupted move; any other target refuses.
pub(super) fn relink(from: &File, to: &File, name: &str) -> io::Result<()> {
    match fs::linkat(from, name, to, name, AtFlags::empty()) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(error) => return Err(error.into()),
    }
    let source = fs::statat(from, name, AtFlags::SYMLINK_NOFOLLOW)?;
    let target = fs::statat(to, name, AtFlags::SYMLINK_NOFOLLOW)?;
    if (source.st_dev, source.st_ino) != (target.st_dev, target.st_ino) {
        return Err(io::Error::new(
            ErrorKind::AlreadyExists,
            "A different page already has this identity there. Both pages were kept.",
        ));
    }
    to.sync_all()?;
    // Think undoing its own fresh save can remove the source first; the page is moved either way.
    match withdraw(from, name) {
        Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// The regular names in `directory` that start with `prefix`, sorted. Hidden names never match.
pub(super) fn starting(directory: &File, prefix: &str) -> io::Result<Vec<String>> {
    let mut found = Vec::new();
    for item in Dir::read_from(directory)? {
        let item = item?;
        if let Ok(name) = item.file_name().to_str()
            && name.starts_with(prefix)
            && !prefix.is_empty()
        {
            found.push(name.to_owned());
        }
    }
    found.sort();
    Ok(found)
}

/// Rename `name` in `from` to `new` in `to`. Refuses a target that already exists.
pub(super) fn rename(from: &File, name: &str, to: &File, new: &str) -> io::Result<()> {
    match fs::statat(to, new, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(_) => return Err(io::Error::from(ErrorKind::AlreadyExists)),
        Err(Errno::NOENT) => {}
        Err(error) => return Err(error.into()),
    }
    fs::renameat(from, name, to, new)?;
    to.sync_all()?;
    from.sync_all()
}

/// Whether `to` holds no `name`, or holds the very file `from` holds as `name`.
pub(super) fn same_file(from: &File, to: &File, name: &str) -> io::Result<bool> {
    let target = match fs::statat(to, name, AtFlags::SYMLINK_NOFOLLOW) {
        Ok(target) => target,
        Err(Errno::NOENT) => return Ok(true),
        Err(error) => return Err(error.into()),
    };
    let source = fs::statat(from, name, AtFlags::SYMLINK_NOFOLLOW)?;
    Ok((source.st_dev, source.st_ino) == (target.st_dev, target.st_ino))
}
