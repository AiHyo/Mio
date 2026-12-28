//! 和 Mac 版 InputTests.swift 里的“存储”、CardTests.swift 里换格式的那几条对应
use std::fs;
use std::path::PathBuf;

use mio_core::database::{Coat, Database, Problem, VERSION};
use mio_core::day::Day;
use mio_core::id::Id;
use mio_core::reminders::{Plan, upcoming_total, yearly_total};
use mio_core::store::{KEPT_BACKUPS, Source, Store};
use mio_core::subscription::{Cycle, Snooze, Subscription, Told};

const TODAY: Day = Day(20811);

struct Temporary(Store);
impl Temporary {
    fn new() -> Self { Self(Store::new(std::env::temp_dir().join(format!("mio-test-{}", Id::new())))) }
    fn write(&self, text: &str) {
        fs::create_dir_all(&self.0.folder).unwrap();
        fs::write(self.0.file(), text).unwrap();
    }
}
impl std::ops::Deref for Temporary {
    type Target = Store;
    fn deref(&self) -> &Store { &self.0 }
}
impl Drop for Temporary {
    fn drop(&mut self) { let _ = fs::remove_dir_all(&self.0.folder); }
}

fn sample(n: i64) -> Database {
    let subscriptions = (0..n).map(|k| Subscription::new(&format!("订阅{k}"), 10.into(), "USD", Cycle::MONTHLY, TODAY + 1, vec![3, 1])).collect();
    Database { subscriptions, ..Database::default() }
}
fn names(folder: PathBuf, prefix: &str) -> Vec<String> { fs::read_dir(folder).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter(|n| n.starts_with(prefix)).collect() }

#[test]
fn 存了再读完全一样() {
    let (store, mut db) = (Temporary::new(), sample(3));
    db.subscriptions[0].handled = Some(TODAY + 1);
    db.subscriptions[1].snooze = Some(Snooze { due: TODAY + 1, until: 1_800_000_000 });
    db.subscriptions[2].told = Some(Told { due: TODAY + 1, on: TODAY });
    (db.settings.hotkey, db.settings.mac_hotkey, db.settings.setup_seen, db.settings.coat) = (Some("6-77".into()), Some("768-46".into()), true, Coat::Apricot);
    db.settings.muted = vec!["a@example.com".into()];
    store.save(&db, TODAY).unwrap();
    assert_eq!(store.load(), (db, Source::File));
}

#[test]
fn 第一次打开是空的() { assert_eq!(Temporary::new().load(), (Database::default(), Source::Fresh)); }

#[test]
fn 主文件坏了退到备份_坏文件留着() {
    let store = Temporary::new();
    store.save(&sample(1), TODAY - 1).unwrap();
    store.save(&sample(2), TODAY).unwrap();
    store.write("{坏掉");
    let (db, from) = store.load();
    assert_eq!((db.subscriptions.len(), from), (1, Source::Backup("mio-2026-12-24.json".into())));
    assert_eq!(names(store.folder.clone(), "mio-damaged-").len(), 1);
}

#[test]
fn 更新版本写的只看不动() {
    let store = Temporary::new();
    store.save(&sample(1), TODAY).unwrap();
    for text in [format!(r#"{{"version":{},"subscriptions":[{{"anchor":"2026-12-25","name":"新"}}],"tags":[1]}}"#, VERSION + 1), r#"{"version":9,"items":{}}"#.into()] {
        store.write(&text);
        assert_eq!(store.load().1, Source::Newer);
        assert_eq!(fs::read_to_string(store.file()).unwrap(), text, "原来的文件不能动");
        assert_eq!(Database::decode(text.as_bytes()), Err(Problem::Newer));
    }
}

/// 别的程序占着文件，或者没有权限：不能当成没有，更不能盖掉
#[cfg(unix)]
#[test]
fn 读不出来又挪不开时只看不动() {
    use std::os::unix::fs::PermissionsExt;
    let store = Temporary::new();
    let mode = |p: PathBuf, m| fs::set_permissions(p, fs::Permissions::from_mode(m)).unwrap();
    store.save(&sample(1), TODAY - 1).unwrap();
    store.save(&sample(2), TODAY).unwrap();
    mode(store.file(), 0o000);
    mode(store.folder.clone(), 0o500);
    let (db, from) = store.load();
    mode(store.folder.clone(), 0o700);
    assert_eq!((db.subscriptions.len(), from), (1, Source::Stuck));
}

#[cfg(windows)]
#[test]
fn 读不出来又挪不开时只看不动() {
    use std::os::windows::fs::OpenOptionsExt;
    let store = Temporary::new();
    store.save(&sample(1), TODAY - 1).unwrap();
    store.save(&sample(2), TODAY).unwrap();
    let held = fs::OpenOptions::new().read(true).share_mode(0).open(store.file()).unwrap();
    let (db, from) = store.load();
    assert_eq!((db.subscriptions.len(), from), (1, Source::Stuck));
    assert!(store.save(&sample(3), TODAY).is_err());
    drop(held);
    assert_eq!(store.load().0.subscriptions.len(), 2);
}

#[test]
fn 离谱的数字收到合理范围() {
    let wild = r#"{"subscriptions":[{"id":"00000000-0000-0000-0000-000000000001","anchor":"2026-12-25","amount":"-5","leads":[-9223372036854775808,9223372036854775807,3,3,1],"monthDay":77,"cycle":{"count":9223372036854775807,"unit":"year"}},{"id":"00000000-0000-0000-0000-000000000001","anchor":"2026-12-25","amount":"NaN","leads":[40],"cycle":{"count":-3,"unit":"month"}}]}"#;
    let all = Database::decode(wild.as_bytes()).unwrap().subscriptions;
    assert!(all[0].leads == [3, 1] && all[0].amount == 0.into() && all[0].month_day.is_none() && all[0].cycle.count == 99);
    assert!(all[1].cycle.count == 1 && all[1].leads.is_empty() && all[1].amount == 0.into());
    assert_ne!(all[0].id, all[1].id, "编号不能重复");
    Plan { remind_at: 540, quiet: true, zone: &mio_core::day::GMT }.upcoming(&all, 1_798_000_000, 400, 60);
    assert!(upcoming_total(&all, TODAY, 30).len() == 1 && yearly_total(&all).len() == 1);
    assert!(Database::decode(br#"{"subscriptions":[{"anchor":"99999999999-01-01"}]}"#).is_err());
}

#[test]
fn 备份只留最近七份() {
    let store = Temporary::new();
    for n in 0..12 { store.save(&sample(n), Day::new(2026, 12, 1) + n).unwrap(); }
    assert_eq!((store.backup_names().len(), store.backup_names().pop().unwrap().as_str()), (KEPT_BACKUPS, "mio-2026-12-12.json"));
    // 导入前单独留的那份不算在内，也不会被清掉
    store.keep_copy(&sample(5), "before-import-1.json").unwrap();
    store.save(&sample(1), Day::new(2026, 12, 20)).unwrap();
    assert_eq!(store.backup_names().len(), KEPT_BACKUPS);
    assert_eq!(Database::decode(&fs::read(store.backups().join("before-import-1.json")).unwrap()).unwrap().subscriptions.len(), 5);
}

#[test]
fn 缺了字段的旧文件也能读() {
    let db = Database::decode(r#"{"subscriptions":[{"anchor":"2026-12-25","name":"旧","amount":"9.99"}],"settings":{"coat":"calico","quiet":false,"pictures":true}}"#.as_bytes()).unwrap();
    assert!(db.subscriptions[0].amount.plain() == "9.99" && db.subscriptions[0].cycle == Cycle::MONTHLY && db.settings.coat == Coat::Patch && !db.settings.quiet && db.settings.remind_at == 540);
    assert!(!db.settings.auto_pictures, "以前默认取图，存下的那一项不算数");
}

#[test]
fn 第一版的文件换成新格式() {
    let store = Temporary::new();
    let old = r#"{"version":1,"subscriptions":[{"name":"A","anchor":"2027-01-01","card":"Visa 1234"},{"name":"B","anchor":"2027-01-02","card":"visa ••1234","ended":"2026-12-01"},{"name":"C","anchor":"2027-01-03","card":"招行"},{"name":"D","anchor":"2027-01-04","card":""},{"name":"E","anchor":"2027-01-05"}],"settings":{"remindAt":600}}"#;
    store.write(old);
    let (db, from) = store.load();
    assert_eq!((from, db.settings.remind_at, db.cards.iter().map(|c| c.brand()).collect::<Vec<_>>()), (Source::File, 600, vec!["visa", "招行"]));
    assert_eq!(db.subscriptions.iter().map(|s| db.cards.iter().position(|c| Some(c.id) == s.card)).collect::<Vec<_>>(), [Some(0), Some(0), Some(1), None, None]);
    // 原来的留不下来，就不能盖掉
    fs::write(store.backups(), "占着位置").unwrap();
    assert!(store.save(&db, TODAY).is_err() && fs::read_to_string(store.file()).unwrap() == old);
    fs::remove_file(store.backups()).unwrap();
    // 留好了再换，以后不会盖掉
    let kept = store.backups().join("format-1.json");
    for d in [TODAY, TODAY + 1] {
        store.save(&db, d).unwrap();
        assert_eq!(fs::read_to_string(&kept).unwrap(), old);
    }
    assert_eq!(store.load(), (db, Source::File));
    // 回到旧版用过一阵再升上来的，另留一份，存几次都只多一份
    let later = old.replace("招行", "工行");
    for _ in 0..2 {
        store.write(&later);
        let (new, _) = store.load();
        store.save(&new, TODAY + 1).unwrap();
    }
    let mut copies: Vec<_> = names(store.backups(), "format-").into_iter().map(|n| fs::read_to_string(store.backups().join(n)).unwrap()).collect();
    copies.sort();
    let mut want = vec![old.to_owned(), later];
    want.sort();
    assert_eq!(copies, want);
}

#[test]
fn 手改坏的卡不影响别的() {
    let (id, other) = (Id::new(), Id::new());
    let text = format!(r#"{{"version":2,"cards":[{{"id":"{id}","brand":"visa","kind":"gold","last4":"4111111111111234"}},{{"id":"{id}","last4":5}}],"subscriptions":[{{"id":"{id}","name":"A","anchor":"2027-01-01","card":"{id}"}},{{"name":"B","anchor":"2027-01-01","card":"{other}"}}]}}"#);
    let db = Database::decode(text.as_bytes()).unwrap();
    assert!(db.cards.len() == 2 && db.cards[0].id == id && db.cards[1].id != id && db.cards[0].kind.is_none());
    assert_eq!((db.cards[0].last4(), db.cards[1].last4()), ("1234", ""));
    assert_eq!((db.subscriptions[0].card, db.subscriptions[1].card), (Some(id), None));
}

#[test]
fn 开着的时候文件被换掉_新版的不盖_坏的挪开() {
    let store = Temporary::new();
    store.save(&sample(1), TODAY).unwrap();
    let newer = format!(r#"{{"version": {}, "subscriptions": []}}"#, VERSION + 1);
    store.write(&newer);
    assert!(store.save(&sample(2), TODAY).is_err() && fs::read_to_string(store.file()).unwrap() == newer);
    let old = |n: usize| names(store.folder.clone(), "mio-damaged-").iter().for_each(|x| fs::rename(store.folder.join(x), store.folder.join(format!("旧{n}"))).unwrap());
    for (n, broken) in ["{坏掉", r#"{"version": 2, "subscriptions": "不是列表"}"#].into_iter().enumerate() {
        store.write(broken);
        store.save(&sample(2), TODAY).unwrap();
        assert_eq!((store.load().0.subscriptions.len(), names(store.folder.clone(), "mio-damaged-").len()), (2, 1));
        old(n);
    }
}
