//! Exercise replacement failure only in a private directory with fixture copies.
#![cfg(windows)]

use futures::executor::block_on;
use rnote_engine::{engine::EngineSnapshot, utils::atomic_save_to_file};
use std::{fs, os::windows::fs::OpenOptionsExt};

#[test]
fn sharing_violation_preserves_existing_document_and_allows_retry() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("test-copy.rnote");
    let old = include_bytes!("../../../misc/file-tests/v0-14-2-test.rnote");
    let replacement = include_bytes!("../../../misc/file-tests/v0-15-0-test.rnote");
    fs::write(&path, old)?;

    // FILE_SHARE_READ without FILE_SHARE_DELETE prevents replacing this copy.
    let lock = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(&path)?;
    let err = atomic_save_to_file(&path, replacement).unwrap_err();
    assert!(err.to_string().contains("persist"), "{err:#}");
    assert_eq!(fs::read(&path)?, old.as_slice());
    // PersistError owns the recoverable NamedTempFile until the error is dropped.
    drop(err);
    assert_eq!(fs::read_dir(temp.path())?.count(), 1);
    drop(lock);
    block_on(EngineSnapshot::load_from_rnote_bytes(fs::read(&path)?))?;

    atomic_save_to_file(&path, replacement)?;
    assert_eq!(fs::read(&path)?, replacement.as_slice());
    block_on(EngineSnapshot::load_from_rnote_bytes(fs::read(&path)?))?;
    assert_eq!(fs::read_dir(temp.path())?.count(), 1);
    Ok(())
}
