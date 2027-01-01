// Short-lived state shared by both local slots. Lock a stable inode, never
// the JSON file that gets replaced. No lock is held across an await.
use super::*;
use serde::{de::DeserializeOwned, Serialize};
use std::{collections::HashMap, fs::{self, File, OpenOptions}, os::unix::fs::{DirBuilderExt, OpenOptionsExt}};

#[cfg(not(test))]
fn root() -> PathBuf { config_root().join("transient-v1") }
#[cfg(test)]
fn root() -> PathBuf {
    static DIR: std::sync::LazyLock<PathBuf> = std::sync::LazyLock::new(||
        std::env::temp_dir().join(id("rustidc-test-")));
    DIR.clone()
}

pub fn lock(name: &str) -> Result<File> {
    let dir = root();
    fs::DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let file = OpenOptions::new().create(true).truncate(false).mode(0o600)
        .read(true).write(true).open(dir.join(format!("{name}.lock")))?;
    file.lock()?;
    Ok(file)
}

pub fn edit<T: Serialize + DeserializeOwned, R>(
    group: &str, key: &str, change: impl FnOnce(&mut HashMap<String,T>) -> R,
) -> Result<R> {
    let name = format!("{}-{}", group, &hash(key)[..2]);
    let _guard = lock(&name)?;
    let path = root().join(&name);
    let mut map = match fs::read(&path) {
        Ok(data) => serde_json::from_slice(&data).unwrap_or_else(|_| {
            eprintln!("warning: invalid transient state, resetting shard {name}");
            HashMap::new()
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => HashMap::new(),
        Err(e) => return Err(e.into()),
    };
    let result = change(&mut map);
    let tmp = path.with_extension("tmp");
    let file = OpenOptions::new().create(true).write(true).truncate(true).mode(0o600).open(&tmp)?;
    serde_json::to_writer(file, &map)?;
    fs::rename(tmp, path)?;
    Ok(result)
}

#[test]
fn concurrent_edits_preserve_every_increment() {
    let key = id("");
    std::thread::scope(|scope| {
        for _ in 0..8 {
            scope.spawn(|| edit::<u32,_>("count", &key, |m| *m.entry(key.clone()).or_default() += 1).unwrap());
        }
    });
    assert_eq!(edit::<u32,_>("count", &key, |m| m[&key]).unwrap(), 8);
}

#[test]
fn invalid_shards_restart_empty_and_persist_changes() -> Result<()> {
    let key = id("");
    let path = root().join(format!("recover-{}", &hash(&key)[..2]));
    fs::create_dir_all(root())?;
    for data in ["", "{broken", r#"{"old":"wrong type"}"#] {
        fs::write(&path, data)?;
        edit::<u32,_>("recover", &key, |map| {
            assert!(map.is_empty());
            map.insert(key.clone(), 42);
        })?;
        let saved: HashMap<String,u32> = serde_json::from_slice(&fs::read(&path)?)?;
        assert_eq!(saved[&key], 42);
    }
    // A failed temporary write must leave the published snapshot intact.
    let tmp = path.with_extension("tmp");
    fs::create_dir(&tmp)?;
    assert!(edit::<u32,_>("recover", &key, |map| map.clear()).is_err());
    fs::remove_dir(tmp)?;
    assert_eq!(edit::<u32,_>("recover", &key, |map| map[&key])?, 42);
    fs::remove_file(&path)?;
    fs::create_dir(&path)?;
    assert!(edit::<u32,_>("recover", &key, |_| panic!("unexpected reset")).is_err());
    fs::remove_dir(path)?;
    Ok(())
}
