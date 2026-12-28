use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::T;
use crate::database::{Database, Problem, VERSION, age_of};
use crate::day::Day;

/// 一个 JSON 文件加最近几天的备份
pub struct Store {
    pub folder: PathBuf,
}

pub const KEPT_BACKUPS: usize = 7;

/// Newer 是更新版本的 Mio 写的，Stuck 是读不出来又挪不开的：这两种只能看，不能写，免得盖掉原来的
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Source {
    File,
    Backup(String),
    Fresh,
    Newer,
    Stuck,
}

fn now() -> u64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) }

impl Store {
    pub fn new(folder: impl Into<PathBuf>) -> Self { Self { folder: folder.into() } }
    pub fn file(&self) -> PathBuf { self.folder.join("mio.json") }
    pub fn backups(&self) -> PathBuf { self.folder.join("Backups") }

    /// 主文件读不出来时改名留着，再退到最近一份能读的备份
    pub fn load(&self) -> (Database, Source) {
        let mut stuck = false;
        // 读不了不等于没有：只有确实没有这个文件，才当第一次打开
        match fs::read(self.file()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            read => match read.map_err(|e| Problem::Broken(e.to_string())).and_then(|data| Database::decode(&data)) {
                Ok(db) => return (db, Source::File),
                Err(Problem::Newer) => return (fs::read(self.file()).ok().and_then(|d| Database::peek(&d).ok()).unwrap_or_default(), Source::Newer),
                Err(Problem::Broken(_)) => stuck = fs::rename(self.file(), self.folder.join(format!("mio-damaged-{}.json", now()))).is_err(),
            },
        }
        for name in self.backup_names().into_iter().rev() {
            if let Some(db) = fs::read(self.backups().join(&name)).ok().and_then(|d| Database::decode(&d).ok()) { return (db, if stuck { Source::Stuck } else { Source::Backup(name) }); }
        }
        (Database::default(), if stuck { Source::Stuck } else { Source::Fresh })
    }

    /// 先写到旁边，再换上去。让硬盘保证内容比改名先写好，中途断电，留下的不是旧的就是新的，不会是半份
    fn write(data: &[u8], to: &Path) -> io::Result<()> {
        let temp = to.with_extension("json.new");
        let mut f = File::create(&temp)?;
        #[cfg(unix)]
        f.set_permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600))?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&temp, to)
    }

    /// 文件还是旧格式的，换之前原样留一份。留不下来就不换：旧版的 Mio 读不了新格式，盖掉就回不去了
    fn keep_old(&self) -> io::Result<()> {
        let data = match fs::read(self.file()) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
            data => data?,
        };
        let age = match age_of(&data) {
            // 开着的时候被换成了新版写的，不能盖
            Ok(a) if a > VERSION => return Err(io::Error::other(T!("数据来自更新版本的 Mio"))),
            Ok(a) if a < VERSION => a,
            Ok(_) if Database::decode(&data).is_ok() => return Ok(()),
            // 开着的时候坏了，挪开留着
            _ => return fs::rename(self.file(), self.folder.join(format!("mio-damaged-{}.json", now()))),
        };
        // 回到旧版用过一阵再升上来的，和上次留的不一样，另留一份
        let kept: Vec<_> = names(&self.backups())?.into_iter().filter(|n| n.starts_with("format-")).collect();
        if kept.iter().any(|n| fs::read(self.backups().join(n)).is_ok_and(|d| d == data)) { return Ok(()); }
        let name = format!("format-{age}.json");
        Self::write(&data, &self.backups().join(if kept.contains(&name) { format!("format-{age}-{}.json", now()) } else { name }))
    }

    /// 导入备份之前，把现在的数据单独留一份
    pub fn keep_copy(&self, database: &Database, name: &str) -> io::Result<()> {
        fs::create_dir_all(self.backups())?;
        Self::write(database.encode().as_bytes(), &self.backups().join(name))
    }

    pub fn backup_names(&self) -> Vec<String> {
        let mut out: Vec<_> = names(&self.backups()).unwrap_or_default().into_iter().filter(|n| n.starts_with("mio-") && n.ends_with(".json")).collect();
        out.sort();
        out
    }

    /// 每天第一次改动前，先把改动前的文件留一份
    pub fn save(&self, database: &Database, today: Day) -> io::Result<()> {
        fs::create_dir_all(self.backups())?;
        self.keep_old()?;
        let copy = self.backups().join(format!("mio-{}.json", today.iso()));
        if self.file().exists() && !copy.exists() {
            let _ = fs::read(self.file()).and_then(|old| Self::write(&old, &copy));
            let all = self.backup_names();
            for old in &all[..all.len().saturating_sub(KEPT_BACKUPS)] { let _ = fs::remove_file(self.backups().join(old)); }
        }
        Self::write(database.encode().as_bytes(), &self.file())
    }
}

fn names(folder: &Path) -> io::Result<Vec<String>> { fs::read_dir(folder)?.map(|e| Ok(e?.file_name().to_string_lossy().into_owned())).collect() }
