//! Capture a source revision once; both discovery and execution consume those exact bytes.
mod git_object;
use crate::domain::{SnapshotId, digest, is_digest};
use crate::{Error, Result};
pub(crate) use git_object::CommitObject;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Member {
    pub mode: u32,
    pub length: u64,
    pub digest: String,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Manifest {
    // The manifest digest binds the build, including the metadata mode.
    // Old and ID-only snapshots keep their exact previous representation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) commit_object: Option<CommitObject>,
    pub source: String,
    pub revision: String,
    pub files: BTreeMap<String, Member>,
}
#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Snapshot {
    pub id: SnapshotId,
    pub manifest: Manifest,
}
const PLAIN: u32 = 0o100644;
const EXEC: u32 = 0o100755;
const LINK: u32 = 0o120000;

fn error(msg: &str) -> Error {
    Error::Invalid(msg.to_owned())
}
fn relative(s: &str) -> Result<&Path> {
    let p = Path::new(s);
    if s.is_empty()
        || !p.components().all(|c| matches!(c, Component::Normal(_)))
        || s.split('/').any(|x| x.is_empty() || x == "." || x == "..")
    {
        return Err(error("invalid relative snapshot path"));
    }
    Ok(p)
}
pub(crate) fn safe_link(path: &Path, target: &str) -> Result<()> {
    let mut depth = path.parent().map_or(0, |p| p.components().count());
    for c in Path::new(target).components() {
        match c {
            Component::Normal(_) => depth += 1,
            Component::CurDir => (),
            Component::ParentDir if depth > 0 => depth -= 1,
            _ => return Err(error("symbolic link leaves bound snapshot")),
        }
    }
    if target.is_empty() {
        return Err(error("empty symbolic link"));
    }
    Ok(())
}
pub fn identity_digest(mode: u32, sha: &str) -> String {
    if mode == PLAIN {
        sha.to_owned()
    } else {
        digest(format!("git-mode-{mode:o}/{sha}").as_bytes())
    }
}
impl Member {
    pub(crate) fn send(&self, pack: &mut File, output: &mut impl Write) -> Result<u64> {
        let (length, sha256) = transfer(&mut Read::by_ref(pack).take(self.length), output)?;
        if length != self.length || sha256 != self.digest {
            return Err(error("source pack differs from its manifest"));
        }
        Ok(length)
    }
}
impl Snapshot {
    /// Only Git-resolved commits are eligible. WORKTREE never denotes a commit,
    /// even if the submitting directory is currently clean.
    pub(crate) fn commit(&self) -> Result<&str> {
        let id = self.manifest.revision.as_str();
        if !matches!(id.len(), 40 | 64)
            || id.bytes().all(|c| c == b'0')
            || !id
                .bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
        {
            return Err(error(
                "--git-revision needs a pinned Git commit, not a working directory",
            ));
        }
        Ok(id)
    }
    pub(crate) fn load(root: &Path, id: &SnapshotId) -> Result<Self> {
        if !is_digest(id.as_str()) {
            return Err(error("invalid stored snapshot id"));
        }
        let stored: Self =
            serde_json::from_reader(File::open(root.join(id.as_str()).join("manifest"))?)?;
        stored.check()?;
        if &stored.id != id {
            return Err(error("stored snapshot identity mismatch"));
        }
        Ok(stored)
    }

    pub(crate) fn distinct_source_bytes(&self) -> Result<u64> {
        let mut lengths = BTreeMap::new();
        for m in self.manifest.files.values() {
            if lengths
                .insert(&m.digest, m.length)
                .is_some_and(|previous| previous != m.length)
            {
                return Err(error("inconsistent source object length"));
            }
        }
        lengths
            .into_values()
            .try_fold(0u64, u64::checked_add)
            .ok_or_else(|| error("source length overflow"))
    }

    pub fn identity_manifest(&self) -> crate::domain::IdentityManifest {
        self.manifest
            .files
            .iter()
            .map(|(p, m)| (p.clone(), identity_digest(m.mode, &m.digest)))
            .collect()
    }
    pub(crate) fn send_members(
        &self,
        pack: &mut File,
        requested: &[usize],
        output: &mut impl Write,
    ) -> Result<u64> {
        self.send_selected(pack, requested, |member, pack| member.send(pack, output))
    }

    pub(crate) fn send_selected(
        &self,
        pack: &mut File,
        requested: &[usize],
        mut send: impl FnMut(&Member, &mut File) -> Result<u64>,
    ) -> Result<u64> {
        let mut offset = 0u64;
        let mut sent = 0u64;
        let mut indices = requested.iter().copied().peekable();
        for (index, member) in self.manifest.files.values().enumerate() {
            if indices.next_if_eq(&index).is_some() {
                pack.seek(SeekFrom::Start(offset))?;
                sent = sent
                    .checked_add(send(member, pack)?)
                    .ok_or_else(|| error("source length overflow"))?;
            }
            offset = offset
                .checked_add(member.length)
                .ok_or_else(|| error("source length overflow"))?;
        }
        if indices.next().is_some() {
            return Err(error("invalid source object selection"));
        }
        Ok(sent)
    }

    pub fn check(&self) -> Result<()> {
        if self.id.as_str() != digest(&serde_json::to_vec(&self.manifest)?)
            || self.manifest.files.is_empty()
            || self.manifest.source.is_empty()
        {
            return Err(error("snapshot manifest mismatch"));
        }
        if self.manifest.commit_object.is_some() {
            self.commit()?;
        }
        for (p, m) in &self.manifest.files {
            let path = relative(p)?;
            if !matches!(m.mode, PLAIN | EXEC | LINK)
                || !is_digest(&m.digest)
                || path
                    .ancestors()
                    .skip(1)
                    .filter_map(Path::to_str)
                    .any(|s| self.manifest.files.contains_key(s))
            {
                return Err(error("invalid snapshot member or parent"));
            }
        }
        Ok(())
    }
}
// Both the tree walk and blob reads must refer to the actual object IDs,
// even when the developer has local replacement refs.
fn source_git(repo: &Path) -> Command {
    let mut cmd = Command::new("git");
    cmd.arg("--no-replace-objects").arg("-C").arg(repo);
    cmd
}
fn git(repo: &Path, args: &[&str]) -> Result<Vec<u8>> {
    let out = source_git(repo).args(args).output()?;
    if !out.status.success() {
        return Err(Error::Invalid(
            String::from_utf8_lossy(&out.stderr).trim().to_owned(),
        ));
    }
    Ok(out.stdout)
}
fn git_text(repo: &Path, args: &[&str]) -> Result<String> {
    String::from_utf8(git(repo, args)?)
        .map(|s| s.trim_end().to_owned())
        .map_err(|_| error("non UTF-8 repository locator"))
}
fn transfer(input: &mut impl Read, output: &mut impl Write) -> Result<(u64, String)> {
    Ok(crate::payload::copy_hashed(input, output, |_| {})?)
}
fn git_members(repo: &Path, revision: &str, pack: &mut File) -> Result<BTreeMap<String, Member>> {
    let listing = git(repo, &["ls-tree", "-rz", "--full-tree", revision])?;
    let mut objects = BTreeMap::new();
    for row in listing.split(|b| *b == 0).filter(|r| !r.is_empty()) {
        let text = std::str::from_utf8(row).map_err(|_| error("non UTF-8 repository member"))?;
        let (head, path) = text
            .split_once('\t')
            .ok_or_else(|| error("invalid git tree entry"))?;
        let mut h = head.split_ascii_whitespace();
        let mode =
            u32::from_str_radix(h.next().unwrap_or(""), 8).map_err(|_| error("git file mode"))?;
        if h.next() != Some("blob") {
            return Err(Error::Invalid(format!(
                "unresolved snapshot member: {path}"
            )));
        }
        let oid = h.next().ok_or_else(|| error("missing blob id"))?;
        relative(path)?;
        objects.insert(path.to_owned(), (mode, oid.to_owned()));
    }
    let mut proc = source_git(repo)
        .args(["cat-file", "--batch"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let mut pipe = proc.stdin.take().unwrap();
    let mut output = BufReader::new(proc.stdout.take().unwrap());
    let mut members = BTreeMap::new();
    let result = (|| -> Result<()> {
        for (path, (mode, oid)) in objects {
            writeln!(pipe, "{oid}")?;
            pipe.flush()?;
            let mut head = String::new();
            output.read_line(&mut head)?;
            let h: Vec<_> = head.split_whitespace().collect();
            if h.len() != 3 || h[0] != oid || h[1] != "blob" {
                return Err(error("missing bound git blob"));
            }
            let length: u64 = h[2].parse().map_err(|_| error("git blob length"))?;
            // Validate against the repository root before a script snapshot
            // nests the tree under code/. An extra prefix must not make an
            // escaping link into a valid link to a sibling input directory.
            let (n, hash) = if mode == LINK {
                if length > 4096 {
                    return Err(error("invalid symbolic link length"));
                }
                let mut target = vec![0; length as usize];
                output.read_exact(&mut target)?;
                safe_link(
                    Path::new(&path),
                    std::str::from_utf8(&target).map_err(|_| error("invalid symbolic link"))?,
                )?;
                pack.write_all(&target)?;
                (length, digest(&target))
            } else {
                transfer(&mut output.by_ref().take(length), pack)?
            };
            let mut end = [0; 1];
            output.read_exact(&mut end)?;
            if n != length || end[0] != b'\n' {
                return Err(error("incomplete git blob"));
            }
            members.insert(
                path,
                Member {
                    mode,
                    length,
                    digest: hash,
                },
            );
        }
        Ok(())
    })();
    drop(pipe);
    drop(output);
    let status = proc.wait()?;
    result?;
    if !status.success() {
        return Err(error("git object reader failed"));
    }
    Ok(members)
}
fn walk(base: &Path, dir: &Path, paths: &mut Vec<String>) -> Result<()> {
    for item in fs::read_dir(dir)? {
        let item = item?;
        let path = item.path();
        let name = item.file_name();
        let ty = item.file_type()?;
        if ty.is_dir() {
            if [".git", ".pytest_cache", "__pycache__"]
                .iter()
                .any(|n| name == *n)
                || path.join("pyvenv.cfg").is_file()
            {
                continue;
            }
            walk(base, &path, paths)?;
        } else if ty.is_file() || ty.is_symlink() {
            let name = path
                .strip_prefix(base)
                .unwrap()
                .to_str()
                .ok_or_else(|| error("non UTF-8 snapshot member"))?;
            relative(name)?;
            paths.push(name.to_owned());
        } else {
            return Err(error("unsupported special file in source snapshot"));
        }
    }
    Ok(())
}
fn disk_members(repo: &Path, pack: &mut File) -> Result<BTreeMap<String, Member>> {
    let mut names = vec![];
    walk(repo, repo, &mut names)?;
    names.sort();
    let mut files = BTreeMap::new();
    for name in names {
        let p = repo.join(&name);
        let meta = fs::symlink_metadata(&p)?;
        let (mode, (length, hash)) = if meta.is_symlink() {
            let target = fs::read_link(&p)?;
            let target = target
                .to_str()
                .ok_or_else(|| error("non UTF-8 symbolic link"))?;
            safe_link(Path::new(&name), target)?;
            (LINK, transfer(&mut target.as_bytes(), pack)?)
        } else {
            (
                if meta.permissions().mode() & 0o111 != 0 {
                    EXEC
                } else {
                    PLAIN
                },
                transfer(&mut File::open(p)?, pack)?,
            )
        };
        files.insert(
            name,
            Member {
                mode,
                length,
                digest: hash,
            },
        );
    }
    Ok(files)
}
pub fn source(repo: &Path) -> Result<String> {
    let base = fs::canonicalize(repo)?;
    let loc = git_text(&base, &["config", "--get", "remote.origin.url"])
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            git_text(
                &base,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            )
            .ok()
        })
        .unwrap_or_else(|| base.to_string_lossy().into_owned());
    Ok(format!("repo-{}", digest(loc.as_bytes())))
}
pub fn capture(root: &Path, repo: &Path, requested: &str) -> Result<Snapshot> {
    capture_build(root, repo, requested, false)
}

pub(crate) fn capture_build(
    root: &Path,
    repo: &Path,
    requested: &str,
    git_commit_object: bool,
) -> Result<Snapshot> {
    capture_source(root, repo, requested, None, git_commit_object)
}

pub(crate) fn capture_script(
    root: &Path,
    repo: &Path,
    requested: &str,
    inputs: &BTreeMap<String, String>,
    objects: &crate::artifacts::Objects,
) -> Result<Snapshot> {
    capture_source(root, repo, requested, Some((inputs, objects)), false)
}

type Inputs<'a> = (&'a BTreeMap<String, String>, &'a crate::artifacts::Objects);

// Legacy bindings could represent local replacement objects. Keep the old
// key derivation only for cleanup, never for a new snapshot read.
fn revision_key(
    source: &str,
    revision: &str,
    inputs: Option<&BTreeMap<String, String>>,
    legacy: bool,
) -> Result<String> {
    let bytes = match inputs {
        None if legacy => serde_json::to_vec(&(source, revision))?,
        None => serde_json::to_vec(&("git/v2", source, revision))?,
        Some(inputs) => serde_json::to_vec(&(
            if legacy { "script/v1" } else { "script/v2" },
            source,
            revision,
            inputs,
        ))?,
    };
    Ok(digest(&bytes))
}

impl Manifest {
    pub(crate) fn revision_keys(&self) -> Result<Vec<String>> {
        let mut keys = Vec::new();
        if let Some(object) = &self.commit_object {
            return Ok(vec![object.cache_key(&self.source, &self.revision)?]);
        }
        if self.revision == "WORKTREE" {
            return Ok(keys);
        }
        let mut append = |inputs: Option<&BTreeMap<String, String>>| -> Result<()> {
            for legacy in [false, true] {
                keys.push(revision_key(&self.source, &self.revision, inputs, legacy)?);
            }
            Ok(())
        };
        append(None)?;
        // Script snapshots have a separate binding for each set of inputs.
        // Removal also compares the snapshot ID before touching any key.
        if self
            .files
            .keys()
            .all(|p| p.starts_with("code/") || p.starts_with("inputs/"))
        {
            let inputs = self
                .files
                .iter()
                .filter_map(|(p, m)| {
                    Some((p.strip_prefix("inputs/")?.to_owned(), m.digest.clone()))
                })
                .collect();
            append(Some(&inputs))?;
        }
        Ok(keys)
    }
}

fn capture_source(
    root: &Path,
    repo: &Path,
    requested: &str,
    script: Option<Inputs<'_>>,
    git_commit_object: bool,
) -> Result<Snapshot> {
    let base = fs::canonicalize(repo)?;
    if requested.is_empty() {
        return Err(error("missing requested revision"));
    }
    fs::create_dir_all(root)?;
    let common = git_text(
        &base,
        &["rev-parse", "--path-format=absolute", "--git-common-dir"],
    )
    .ok();
    let source = git_text(&base, &["config", "--get", "remote.origin.url"])
        .ok()
        .filter(|s| !s.is_empty())
        .or(common.clone())
        .unwrap_or_else(|| base.to_string_lossy().into_owned());
    let source = format!("repo-{}", digest(source.as_bytes()));
    let worktree =
        requested.eq_ignore_ascii_case("worktree") || (common.is_none() && requested == "HEAD");
    let revision = if worktree {
        "WORKTREE".to_owned()
    } else {
        git_text(
            &base,
            &[
                "rev-parse",
                "--verify",
                "--end-of-options",
                &format!("{requested}^{{commit}}"),
            ],
        )?
    };
    let commit_object = if git_commit_object {
        if worktree {
            return Err(error("--git-commit-object needs a pinned Git commit"));
        }
        Some(CommitObject::capture(&base, &revision)?)
    } else {
        None
    };
    // Git commits are immutable. Mutable worktrees must be read again on each submission.
    let mut index = None;
    if !worktree {
        let revisions = root.join("revisions");
        fs::create_dir_all(&revisions)?;
        let key = match &commit_object {
            Some(data) => data.cache_key(&source, &revision)?,
            None => revision_key(&source, &revision, script.map(|(inputs, _)| inputs), false)?,
        };
        let mut file = File::options()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(revisions.join(key))?;
        file.lock()?;
        let mut recorded = String::new();
        file.read_to_string(&mut recorded)?;
        if is_digest(&recorded) && root.join(&recorded).is_dir() {
            let id: SnapshotId = recorded.try_into()?;
            let saved = Snapshot::load(root, &id)?;
            if saved.manifest.source != source
                || saved.manifest.revision != revision
                || saved.manifest.commit_object != commit_object
            {
                return Err(error("cached revision binding mismatch"));
            }
            File::open(root.join(id.as_str()))?.set_modified(std::time::SystemTime::now())?;
            return Ok(saved);
        }
        index = Some((file, revisions));
    }
    let tmp = tempfile::Builder::new()
        .prefix("capture-")
        .tempdir_in(root)?;
    let mut pack = File::create(tmp.path().join("bytes"))?;
    let mut files = if worktree {
        disk_members(&base, &mut pack)?
    } else {
        git_members(&base, &revision, &mut pack)?
    };
    if let Some((inputs, objects)) = script {
        // Keep pack order identical to the sorted manifest. Original source links
        // were already checked against their own root before adding the prefix.
        files = files
            .into_iter()
            .map(|(name, member)| (format!("code/{name}"), member))
            .collect();
        for (name, sha) in inputs {
            relative(name)?;
            let length = objects.append_to(sha, &mut pack)?;
            files.insert(
                format!("inputs/{name}"),
                Member {
                    mode: PLAIN,
                    length,
                    digest: sha.clone(),
                },
            );
        }
    }
    let manifest = Manifest {
        commit_object,
        source,
        revision,
        files,
    };
    let id = digest(&serde_json::to_vec(&manifest)?).try_into()?;
    let snapshot = Snapshot { id, manifest };
    snapshot.check()?;
    let dst = root.join(snapshot.id.as_str());
    pack.sync_all()?;
    let mut header = File::create(tmp.path().join("manifest"))?;
    serde_json::to_writer(&mut header, &snapshot)?;
    header.sync_all()?;
    File::open(tmp.path())?.sync_all()?;
    match fs::rename(tmp.path(), &dst) {
        Ok(()) => File::open(root)?.sync_all()?,
        Err(e)
            if e.kind() == std::io::ErrorKind::DirectoryNotEmpty
                || e.kind() == std::io::ErrorKind::AlreadyExists =>
        {
            let previous: Snapshot = serde_json::from_reader(File::open(dst.join("manifest"))?)?;
            previous.check()?;
            if previous.id != snapshot.id {
                return Err(error("snapshot identity collision"));
            }
            File::open(&dst)?.set_modified(std::time::SystemTime::now())?;
        }
        Err(e) => return Err(e.into()),
    };
    if let Some((mut file, revisions)) = index {
        file.rewind()?;
        file.set_len(0)?;
        file.write_all(snapshot.id.as_str().as_bytes())?;
        file.sync_all()?;
        File::open(revisions)?.sync_all()?;
    }
    Ok(snapshot)
}
pub fn unpack(snap: &Snapshot, input: &mut impl Read, dst: &Path) -> Result<()> {
    snap.check()?;
    fs::create_dir(dst)?;
    for (name, member) in &snap.manifest.files {
        let rel = relative(name)?;
        let path = dst.join(rel);
        fs::create_dir_all(path.parent().unwrap())?;
        let mut bytes = input.take(member.length);
        let (n, hash) = if member.mode == LINK {
            if member.length > 4096 {
                return Err(error("invalid symbolic link length"));
            }
            let mut content = Vec::new();
            let proof = transfer(&mut bytes, &mut content)?;
            let target =
                std::str::from_utf8(&content).map_err(|_| error("invalid symbolic link"))?;
            safe_link(rel, target)?;
            symlink(target, &path)?;
            proof
        } else {
            let mut out = fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(&path)?;
            let proof = transfer(&mut bytes, &mut out)?;
            out.set_permissions(fs::Permissions::from_mode(member.mode & 0o777))?;
            out.sync_all()?;
            proof
        };
        if n != member.length || hash != member.digest {
            return Err(error("incomplete or damaged source member"));
        }
    }
    Ok(())
}
pub fn source_dir(root: &Path, id: &SnapshotId) -> Result<PathBuf> {
    if !is_digest(id.as_str()) {
        return Err(error("invalid snapshot id"));
    }
    Ok(root.join("sources").join(id.as_str()).join("tree"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selected_source_objects_are_hashed_as_they_are_sent() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        let store = tmp.path().join("store");
        fs::create_dir(&repo).unwrap();
        fs::write(repo.join("a"), b"skip").unwrap();
        fs::write(repo.join("b"), b"selected").unwrap();
        let snapshot = capture(&store, &repo, "WORKTREE").unwrap();
        let path = store.join(snapshot.id.as_str()).join("bytes");
        let mut output = Vec::new();
        assert_eq!(
            snapshot
                .send_members(&mut File::open(&path).unwrap(), &[1], &mut output)
                .unwrap(),
            8
        );
        assert_eq!(output, b"selected");
        for bad in [b"skipchanged!".as_slice(), b"skipshort"] {
            fs::write(&path, bad).unwrap();
            assert!(
                snapshot
                    .send_members(&mut File::open(&path).unwrap(), &[1], &mut Vec::new())
                    .is_err()
            );
        }
    }

    #[test]
    fn script_snapshot_keeps_git_links_within_the_original_code_root() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        let store = tmp.path().join("store");
        let objects = crate::artifacts::Objects::open(tmp.path()).unwrap();
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-q"]).unwrap();
        fs::write(repo.join("code"), "original").unwrap();
        symlink("code", repo.join("link")).unwrap();
        let commit = |label| {
            git(&repo, &["add", "."]).unwrap();
            git(
                &repo,
                &[
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@localhost",
                    "commit",
                    "-qm",
                    label,
                ],
            )
            .unwrap();
        };
        commit("internal");
        let input = |mut bytes: &[u8]| {
            let hash = digest(bytes);
            objects
                .receive(
                    &crate::domain::Artifact {
                        length: bytes.len() as u64,
                        sha256: hash.clone(),
                    },
                    &mut bytes,
                )
                .unwrap();
            BTreeMap::from([("data".to_owned(), hash)])
        };
        let capture = |bytes: &[u8]| capture_script(&store, &repo, "HEAD", &input(bytes), &objects);
        let first = capture(b"one").unwrap();
        assert_eq!(first.id, capture(b"one").unwrap().id);
        assert!(
            first
                .manifest
                .revision_keys()
                .unwrap()
                .iter()
                .any(|key| store.join("revisions").join(key).exists())
        );
        assert_ne!(first.id, capture(b"two").unwrap().id);
        fs::remove_file(repo.join("link")).unwrap();
        symlink("../inputs/data", repo.join("link")).unwrap();
        commit("escaping");
        assert!(
            capture(b"one")
                .unwrap_err()
                .to_string()
                .contains("leaves bound snapshot")
        );
    }

    #[test]
    fn pinned_git_revision_and_mutable_worktree_use_separate_bindings() {
        let tmp = tempfile::tempdir().unwrap();
        let repo = tmp.path().join("repo");
        let store = tmp.path().join("store");
        fs::create_dir(&repo).unwrap();
        git(&repo, &["init", "-q"]).unwrap();
        fs::write(repo.join("value"), "A").unwrap();
        git(&repo, &["add", "value"]).unwrap();
        let commit = |label| {
            git(
                &repo,
                &[
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@localhost",
                    "commit",
                    "-qm",
                    label,
                ],
            )
            .unwrap()
        };
        commit("A");
        let a = capture(&store, &repo, "HEAD").unwrap();
        let version = a.manifest.revision.clone();
        let keys = a.manifest.revision_keys().unwrap();
        assert_eq!(keys.len(), 2);
        assert!(store.join("revisions").join(&keys[0]).exists());
        assert_eq!(
            keys[1],
            digest(&serde_json::to_vec(&(&a.manifest.source, &version)).unwrap())
        );
        let bindings = || fs::read_dir(store.join("revisions")).unwrap().count();
        assert_eq!(bindings(), 1);
        fs::write(repo.join("value"), "B").unwrap();
        let warm = capture(&store, &repo, "HEAD").unwrap();
        assert_eq!(a.id, warm.id);
        let work = capture(&store, &repo, "WORKTREE").unwrap();
        assert_ne!(work.id, a.id);
        assert_eq!(bindings(), 1);
        git(&repo, &["add", "value"]).unwrap();
        commit("B");
        let b = capture(&store, &repo, "HEAD").unwrap();
        assert_ne!(a.id, b.id);
        assert_ne!(work.id, b.id);
        assert_eq!(bindings(), 2);
        // Neither the object walk nor the content stream may follow replacements.
        let original_blob = git_text(&repo, &["rev-parse", &format!("{version}:value")]).unwrap();
        let other_blob = git_text(&repo, &["rev-parse", "HEAD:value"]).unwrap();
        for (old, new) in [
            (&version, &b.manifest.revision),
            (&original_blob, &other_blob),
        ] {
            git(&repo, &["replace", old, new]).unwrap();
            let fresh = tmp.path().join(old);
            assert_eq!(capture(&fresh, &repo, &version).unwrap().id, a.id);
            git(&repo, &["replace", "-d", old]).unwrap();
        }
        let back = capture(&store, &repo, &version).unwrap();
        assert_eq!(a.id, back.id);
        assert_eq!(
            fs::read(store.join(back.id.as_str()).join("bytes")).unwrap(),
            b"A"
        );
        assert_eq!(
            fs::read(store.join(b.id.as_str()).join("bytes")).unwrap(),
            b"B"
        );
    }
}

pub(crate) mod source_cache;
pub(crate) mod space;
