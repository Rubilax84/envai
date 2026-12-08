//! On-disk cache of passage embeddings, one file per transcript under
//! `paths.profile_dir(<profile home>)/recall-vectors/<model id>-m<MASK_VERSION>/`.
//! Owner-only (0700/0600) from creation, symlinks are never followed, and corrupt
//! or truncated files are treated as empty.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

use super::cache::transcript_key;
use super::mask::MASK_VERSION;
use crate::core::fsutil;
use crate::core::paths::Paths;

pub(super) const VECTORS_DIR: &str = "recall-vectors";
const MAGIC: &[u8; 4] = b"ERV1";
const FORMAT_VERSION: u32 = 2;
const DIGEST_BYTES: usize = 8;
const HEADER_BYTES: usize = 4 + 4 + 4 + 4;

#[derive(Debug, Clone)]
pub struct VectorCache {
    paths: Paths,
    model_id: String,
    dims: usize,
    mask_version: u32,
}

#[derive(Debug, Clone)]
pub struct TranscriptVectors {
    entries: HashMap<u32, (u32, [u8; DIGEST_BYTES], Vec<f32>)>,
    dims: usize,
}

impl TranscriptVectors {
    fn empty(dims: usize) -> Self {
        Self {
            entries: HashMap::new(),
            dims,
        }
    }

    pub fn get(&self, number: usize, length: u32, time: &str) -> Option<&[f32]> {
        let key = u32::try_from(number).ok()?;
        let (stored_length, stored_digest, vec) = self.entries.get(&key)?;
        if *stored_length != length || *stored_digest != time_digest(time) {
            return None;
        }
        Some(vec.as_slice())
    }

    pub fn insert(&mut self, number: usize, length: u32, time: &str, vector: Vec<f32>) {
        if vector.len() != self.dims || vector.iter().any(|v| !v.is_finite()) {
            return;
        }
        let Ok(key) = u32::try_from(number) else {
            return;
        };
        self.entries
            .insert(key, (length, time_digest(time), vector));
    }
}

impl VectorCache {
    pub fn new(paths: Paths, model_id: &str, dims: usize) -> Self {
        Self::with_mask_version(paths, model_id, dims, MASK_VERSION)
    }

    pub fn with_mask_version(paths: Paths, model_id: &str, dims: usize, mask_version: u32) -> Self {
        Self {
            paths,
            model_id: model_id.to_owned(),
            dims,
            mask_version,
        }
    }

    pub fn dir_for(&self, profile: &Path) -> PathBuf {
        if profile.as_os_str().is_empty() || self.model_id.is_empty() {
            return PathBuf::new();
        }
        self.paths
            .profile_dir(profile)
            .join(VECTORS_DIR)
            .join(format!("{}-m{}", self.model_id, self.mask_version))
    }

    pub fn file_for(&self, profile: &Path, transcript: &Path) -> PathBuf {
        let dir = self.dir_for(profile);
        if dir.as_os_str().is_empty() {
            return PathBuf::new();
        }
        let key = transcript_key(transcript);
        dir.join(format!("v{FORMAT_VERSION}-{key}.evc"))
    }

    pub fn load(&self, profile: &Path, transcript: &Path) -> TranscriptVectors {
        let dir = self.dir_for(profile);
        if dir.as_os_str().is_empty()
            || dir.is_symlink()
            || dir.parent().is_some_and(Path::is_symlink)
        {
            return TranscriptVectors::empty(self.dims);
        }
        let path = self.file_for(profile, transcript);
        let Ok(meta) = fs::symlink_metadata(&path) else {
            return TranscriptVectors::empty(self.dims);
        };
        if meta.file_type().is_symlink() || !meta.is_file() {
            return TranscriptVectors::empty(self.dims);
        }
        let Ok(bytes) = fs::read(&path) else {
            return TranscriptVectors::empty(self.dims);
        };
        decode(&bytes, self.dims).unwrap_or_else(|| TranscriptVectors::empty(self.dims))
    }

    /// Best effort: a write failure only means re-embedding next search.
    pub fn save(&self, profile: &Path, transcript: &Path, table: &TranscriptVectors) {
        let dir = self.dir_for(profile);
        if dir.as_os_str().is_empty() {
            return;
        }
        if dir.is_symlink() || dir.parent().is_some_and(Path::is_symlink) {
            return;
        }
        let Some(bytes) = encode(table) else {
            return;
        };
        if fsutil::private_dir(&dir).is_err() {
            return;
        }
        let _ = fsutil::write_atomic(&self.file_for(profile, transcript), &bytes);
    }

    pub fn get(
        &self,
        profile: &Path,
        transcript: &Path,
        number: usize,
        length: u32,
        time: &str,
    ) -> Option<Vec<f32>> {
        self.load(profile, transcript)
            .get(number, length, time)
            .map(<[f32]>::to_vec)
    }

    pub fn put(&self, profile: &Path, transcript: &Path, items: &[(usize, u32, &str, &[f32])]) {
        if items.is_empty() {
            return;
        }
        let mut table = self.load(profile, transcript);
        for &(number, length, time, vector) in items {
            table.insert(number, length, time, vector.to_vec());
        }
        self.save(profile, transcript, &table);
    }
}

fn time_digest(time: &str) -> [u8; DIGEST_BYTES] {
    let hash = Sha256::digest(time.as_bytes());
    let mut out = [0u8; DIGEST_BYTES];
    out.copy_from_slice(&hash[..DIGEST_BYTES]);
    out
}

fn encode(table: &TranscriptVectors) -> Option<Vec<u8>> {
    let dims = u32::try_from(table.dims).ok()?;
    let count = u32::try_from(table.entries.len()).ok()?;
    let record_bytes = 4usize
        .checked_add(4)?
        .checked_add(DIGEST_BYTES)?
        .checked_add(table.dims.checked_mul(4)?)?;
    let total = HEADER_BYTES.checked_add(table.entries.len().checked_mul(record_bytes)?)?;
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&dims.to_le_bytes());
    out.extend_from_slice(&count.to_le_bytes());
    for (&number, (length, digest, vector)) in &table.entries {
        if vector.len() != table.dims {
            return None;
        }
        out.extend_from_slice(&number.to_le_bytes());
        out.extend_from_slice(&length.to_le_bytes());
        out.extend_from_slice(digest);
        for &value in vector {
            out.extend_from_slice(&value.to_le_bytes());
        }
    }
    Some(out)
}

fn decode(bytes: &[u8], expected_dims: usize) -> Option<TranscriptVectors> {
    if bytes.len() < HEADER_BYTES || &bytes[..4] != MAGIC {
        return None;
    }
    let version = u32::from_le_bytes(bytes[4..8].try_into().ok()?);
    let dims = u32::from_le_bytes(bytes[8..12].try_into().ok()?) as usize;
    let count = u32::from_le_bytes(bytes[12..16].try_into().ok()?) as usize;
    if version != FORMAT_VERSION || dims != expected_dims {
        return None;
    }
    let record_bytes = 4usize
        .checked_add(4)?
        .checked_add(DIGEST_BYTES)?
        .checked_add(dims.checked_mul(4)?)?;
    let expected_len = HEADER_BYTES.checked_add(count.checked_mul(record_bytes)?)?;
    if bytes.len() != expected_len {
        return None;
    }

    let mut entries = HashMap::with_capacity(count);
    let mut pos = HEADER_BYTES;
    for _ in 0..count {
        let number = u32::from_le_bytes(bytes[pos..pos + 4].try_into().ok()?);
        pos += 4;
        let length = u32::from_le_bytes(bytes[pos..pos + 4].try_into().ok()?);
        pos += 4;
        let mut digest = [0u8; DIGEST_BYTES];
        digest.copy_from_slice(&bytes[pos..pos + DIGEST_BYTES]);
        pos += DIGEST_BYTES;
        let mut vector = Vec::with_capacity(dims);
        for _ in 0..dims {
            let value = f32::from_le_bytes(bytes[pos..pos + 4].try_into().ok()?);
            if !value.is_finite() {
                return None;
            }
            vector.push(value);
            pos += 4;
        }
        entries.insert(number, (length, digest, vector));
    }
    Some(TranscriptVectors { entries, dims })
}

#[cfg(test)]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;
    use crate::core::nest::Nest;
    use crate::core::trash::Trash;

    fn test_paths(dir: &Path) -> Paths {
        Paths::new(&dir.join("home"), Some(&dir.join("envai")))
    }

    #[test]
    fn lands_under_profile_dir_owner_only_and_handles_corruption() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let profile = paths.profiles_dir().join("work/home");
        let cache = VectorCache::new(paths.clone(), "test-model", 3);
        let transcript = profile.join("projects/-w-app/session.jsonl");

        assert_eq!(
            cache.get(&profile, &transcript, 1, 5, "2026-12-03 09:17"),
            None
        );

        cache.put(
            &profile,
            &transcript,
            &[
                (1, 5, "2026-12-03 09:17", &[0.1, 0.2, 0.3]),
                (2, 5, "2026-12-03 09:18", &[-0.4, 0.5, 0.6]),
            ],
        );
        assert_eq!(
            cache.get(&profile, &transcript, 1, 5, "2026-12-03 09:17"),
            Some(vec![0.1, 0.2, 0.3])
        );
        assert_eq!(
            cache.get(&profile, &transcript, 2, 5, "2026-12-03 09:18"),
            Some(vec![-0.4, 0.5, 0.6])
        );
        // Empty profile path is a no-op.
        assert_eq!(
            cache.get(Path::new(""), &transcript, 1, 5, "2026-12-03 09:17"),
            None
        );
        cache.put(
            Path::new(""),
            &transcript,
            &[(1, 5, "2026-12-03 09:17", &[0.1, 0.2, 0.3])],
        );
        assert!(
            cache
                .file_for(Path::new(""), &transcript)
                .as_os_str()
                .is_empty()
        );
        // Length or timestamp mismatch for the same entry number is a miss.
        assert_eq!(
            cache.get(&profile, &transcript, 1, 6, "2026-12-03 09:17"),
            None
        );
        assert_eq!(
            cache.get(&profile, &transcript, 1, 5, "2026-12-03 09:19"),
            None
        );
        // Missing entry number is a miss.
        assert_eq!(
            cache.get(&profile, &transcript, 99, 5, "2026-12-03 09:17"),
            None
        );

        // Lands under paths.profile_dir(profile)/recall-vectors/<id>-m<MASK_VERSION>/ and nowhere under recall cache dir.
        let expected_vectors = paths.profile_dir(&profile).join("recall-vectors");
        let expected_model_dir = expected_vectors.join(format!("test-model-m{MASK_VERSION}"));
        let file = cache.file_for(&profile, &transcript);
        assert_eq!(cache.dir_for(&profile), expected_model_dir);
        assert!(file.starts_with(&expected_model_dir));
        assert!(file.is_file());
        assert!(!paths.recall_cache_dir().exists());

        // Permissions are 0700 on recall-vectors and <id>-m<MASK_VERSION>, and 0600 on the file.
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&expected_vectors), 0o700);
        assert_eq!(mode(&expected_model_dir), 0o700);
        assert_eq!(mode(&file), 0o600);

        // Truncated file is treated as empty, never an error.
        let mut bytes = fs::read(&file).unwrap();
        bytes.pop();
        fs::write(&file, &bytes).unwrap();
        assert_eq!(
            cache.get(&profile, &transcript, 1, 5, "2026-12-03 09:17"),
            None
        );

        // Garbage bytes are treated as empty.
        fs::write(&file, b"not a vector cache").unwrap();
        assert_eq!(
            cache.get(&profile, &transcript, 1, 5, "2026-12-03 09:17"),
            None
        );
    }

    #[test]
    fn symlink_is_not_followed_on_read_or_write() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let profile = paths.profiles_dir().join("work/home");
        let cache = VectorCache::new(paths.clone(), "test-model", 2);
        let transcript = profile.join("projects/-w-app/linked.jsonl");

        let model_dir = cache.dir_for(&profile);
        fsutil::private_dir(&model_dir).unwrap();
        let target = dir.path().join("secret.bin");
        fs::write(&target, b"untouched").unwrap();
        let file = cache.file_for(&profile, &transcript);
        std::os::unix::fs::symlink(&target, &file).unwrap();

        assert_eq!(
            cache.get(&profile, &transcript, 1, 4, "2026-12-03 09:17"),
            None
        );

        cache.put(
            &profile,
            &transcript,
            &[(1, 4, "2026-12-03 09:17", &[1.0, 0.0])],
        );
        assert_eq!(fs::read(&target).unwrap(), b"untouched");
        assert!(
            !fs::symlink_metadata(&file)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            cache.get(&profile, &transcript, 1, 4, "2026-12-03 09:17"),
            Some(vec![1.0, 0.0])
        );

        // Symlinked recall-vectors folder is neither read from nor written through.
        let other_profile = paths.home.join(".claude-linked");
        let escaped = dir.path().join("escaped");
        fs::create_dir_all(&escaped).unwrap();
        let other_sidecar = paths.profile_dir(&other_profile);
        fsutil::private_dir(&other_sidecar).unwrap();
        std::os::unix::fs::symlink(&escaped, other_sidecar.join("recall-vectors")).unwrap();

        cache.put(
            &other_profile,
            &transcript,
            &[(1, 4, "2026-12-03 09:17", &[1.0, 0.0])],
        );
        assert!(fs::read_dir(&escaped).unwrap().next().is_none());
        assert_eq!(
            cache.get(&other_profile, &transcript, 1, 4, "2026-12-03 09:17"),
            None
        );

        // Symlinked model folder is neither read from nor written through.
        let model_link_profile = paths.home.join(".claude-model-link");
        let model_vectors = paths
            .profile_dir(&model_link_profile)
            .join("recall-vectors");
        fsutil::private_dir(&model_vectors).unwrap();
        std::os::unix::fs::symlink(
            &escaped,
            model_vectors.join(format!("test-model-m{MASK_VERSION}")),
        )
        .unwrap();

        cache.put(
            &model_link_profile,
            &transcript,
            &[(1, 4, "2026-12-03 09:17", &[1.0, 0.0])],
        );
        assert!(fs::read_dir(&escaped).unwrap().next().is_none());
        assert_eq!(
            cache.get(&model_link_profile, &transcript, 1, 4, "2026-12-03 09:17"),
            None
        );
    }

    #[test]
    fn removing_profile_leaves_no_recall_vectors_behind() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let trash = Trash::Mac(dir.path().join("trash"));
        let root = dir.path().join("repo");
        fs::create_dir_all(&root).unwrap();
        let cache = VectorCache::new(paths.clone(), "test-model", 2);

        // Both an envai-made profile and an external profile lose their recall-vectors folder.
        let made_home = paths.profiles_dir().join("work/home");
        let external_home = paths.home.join(".claude-work");
        for profile in [&made_home, &external_home] {
            fs::create_dir_all(profile).unwrap();
            let transcript = profile.join("projects/-w-app/session.jsonl");
            cache.put(
                profile,
                &transcript,
                &[(1, 5, "2026-12-03 09:17", &[1.0, 0.0])],
            );
            let vectors_dir = paths.profile_dir(profile).join("recall-vectors");
            assert!(vectors_dir.is_dir());

            Nest::on_profile(&root, profile, &paths)
                .move_to_trash(&trash)
                .unwrap();
            assert!(!vectors_dir.exists());
        }
    }

    #[test]
    fn mask_version_bump_invalidates_folder() {
        let dir = tempfile::tempdir().unwrap();
        let paths = test_paths(dir.path());
        let profile = paths.profiles_dir().join("work/home");
        let transcript = profile.join("projects/-w-app/session.jsonl");

        let v1 = VectorCache::with_mask_version(paths.clone(), "test-model", 2, 1);
        let v2 = VectorCache::with_mask_version(paths, "test-model", 2, 2);
        assert!(v1.dir_for(&profile).ends_with("test-model-m1"));
        assert!(v2.dir_for(&profile).ends_with("test-model-m2"));

        v1.put(
            &profile,
            &transcript,
            &[(1, 5, "2026-12-03 09:17", &[1.0, 0.0])],
        );
        assert_eq!(
            v1.get(&profile, &transcript, 1, 5, "2026-12-03 09:17"),
            Some(vec![1.0, 0.0])
        );
        assert_eq!(
            v2.get(&profile, &transcript, 1, 5, "2026-12-03 09:17"),
            None
        );
    }
}
