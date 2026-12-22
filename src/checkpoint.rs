//! Single-writer storage for one immutable rigid scene per directory.
//! Keep the newest valid slot untouched until a replacement is complete.
use crate::flight::{
    OrbitalState,
    mechanism::{FrameKey, Mechanism, MotionError},
};
use std::{
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

#[cfg(test)]
#[path = "checkpoint_tests.rs"]
mod tests;

// KMS version 1 wraps exactly one KMF record. Little-endian generation
// followed by the record and a CRC-32 of all preceding bytes.
const TAG: &[u8; 4] = b"KMS\x01";
const HEADER: usize = TAG.len() + 8;
const TRAILER: usize = 4;

fn checksum(bytes: &[u8]) -> u32 {
    let mut crc = u32::MAX;
    #[cfg(all(target_arch = "aarch64", target_feature = "crc"))]
    let bytes = {
        let (words, tail) = bytes.as_chunks::<8>();
        for &word in words {
            // SAFETY: CRC support is required by this compile target.
            // Use IEEE CRC-32 in stream order, including unaligned input.
            crc = unsafe { std::arch::aarch64::__crc32d(crc, u64::from_le_bytes(word)) };
        }
        tail
    };
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = (crc >> 1) ^ ((crc & 1).wrapping_neg() & 0xedb8_8320);
        }
    }
    !crc
}

fn invalid(e: MotionError) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("motion record: {e:?}"))
}

pub struct MotionStore {
    dir: PathBuf,
    key: FrameKey,
    _lock: File,
}

impl MotionStore {
    /// Hold an exclusive advisory lock until this store is dropped.
    pub fn open(dir: &Path, key: FrameKey) -> io::Result<Self> {
        fs::create_dir_all(dir)?;
        let dir = fs::canonicalize(dir)?;
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(dir.join("writer.lock"))?;
        lock.try_lock()?;
        Ok(Self {
            dir,
            key,
            _lock: lock,
        })
    }

    fn slot(&self, generation: u64) -> PathBuf {
        self.dir.join(if generation & 1 == 0 {
            "0.kms"
        } else {
            "1.kms"
        })
    }

    // A short write or bad checksum can fall back. Propagate I/O errors
    // so a temporarily unreadable slot can never become the write target.
    fn latest(&self, scene: &Mechanism) -> io::Result<Option<(u64, Vec<u8>)>> {
        let size = scene
            .motion_record_size()
            .map_err(invalid)?
            .checked_add(HEADER + TRAILER)
            .ok_or_else(|| invalid(MotionError::Capacity))?;
        let mut latest = None;
        let mut present = false;
        for slot in 0..=1 {
            let file = match File::open(self.slot(slot)) {
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                other => other?,
            };
            present = true;
            let mut bytes = Vec::new();
            file.take(size as u64 + 1).read_to_end(&mut bytes)?;
            if bytes.len() != size {
                continue;
            }
            let (data, trailer) = bytes.split_at(size - TRAILER);
            if checksum(data).to_le_bytes() != trailer {
                continue;
            }
            let Some(record) = data.strip_prefix(TAG) else {
                return Err(invalid(MotionError::Format));
            };
            let generation = u64::from_le_bytes(record[..8].try_into().unwrap());
            if generation == 0 || generation & 1 != slot {
                return Err(invalid(MotionError::Format));
            }
            if latest.as_ref().is_none_or(|(n, _)| generation > *n) {
                bytes.truncate(size - TRAILER);
                latest = Some((generation, bytes));
            }
        }
        if present && latest.is_none() {
            return Err(invalid(MotionError::Format));
        }
        Ok(latest)
    }

    /// Return the generation actually restored. It may be the previous
    /// generation if the newer file was damaged. Never merge two records.
    pub fn restore(&self, scene: &mut Mechanism) -> io::Result<(u64, OrbitalState)> {
        let (generation, record) = self.latest(scene)?.ok_or(io::ErrorKind::NotFound)?;
        let frame = scene
            .restore_motion(self.key, &record[HEADER..])
            .map_err(invalid)?;
        Ok((generation, frame))
    }

    /// Publish a completed step. A failed check or write keeps the last
    /// good slot available to this supervisor and to its successor.
    pub fn publish(&mut self, scene: &Mechanism, frame: OrbitalState) -> io::Result<u64> {
        let mut check = scene.clone();
        let generation = match self.latest(scene)? {
            Some((n, previous)) => {
                check
                    .restore_motion(self.key, &previous[HEADER..])
                    .map_err(invalid)?;
                n.checked_add(1)
                    .ok_or_else(|| invalid(MotionError::Capacity))?
            }
            None => 1,
        };
        let mut bytes = Vec::from(TAG.as_slice());
        bytes.extend_from_slice(&generation.to_le_bytes());
        bytes.extend_from_slice(&scene.save_motion(self.key, frame).map_err(invalid)?);
        check
            .restore_motion(self.key, &bytes[HEADER..])
            .map_err(invalid)?;
        bytes.extend_from_slice(&checksum(&bytes).to_le_bytes());

        // Only the lock holder may stage a write. Never follow a stale
        // temporary path left by an interrupted publication.
        let temp = self.dir.join("pending.kms");
        match fs::remove_file(&temp) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let mut file = File::create_new(&temp)?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        let mut readback = Vec::new();
        File::open(&temp)?
            .take(bytes.len() as u64 + 1)
            .read_to_end(&mut readback)?;
        if readback != bytes {
            return Err(invalid(MotionError::Format));
        }
        fs::rename(temp, self.slot(generation))?;
        Ok(generation)
    }
}
