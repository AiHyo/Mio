use std::fs;
use std::path::PathBuf;
use std::rc::Rc;

use mio_core::bills::{Bill, Offer};
use mio_core::card::{Card, Kind};
use mio_core::database::Database;
use mio_core::day::{Day, Moment};
use mio_core::id::Id;
use mio_core::mail::body::{Block, Body, Kind as What, Picture, Source as Origin};
use mio_core::mail::picture::site;
use mio_core::mail::imap::PicturePart;
use mio_core::mail::man::{self, News};
use mio_core::mail::shelf::Shelf;
use mio_core::money::{self, Amount};
use mio_core::store::Store;
use mio_core::subscription::{Cycle, Status, Unit};

use super::album::Album;
use super::alarm::{Duty, Scene, Sight};
use super::nav::{Page, Slot, Where};
use super::note::Phase;
use super::scan::{Miss, Seen};
use super::update::{Stage, VERSION};
use super::*;

const AT: Where = Where::Panel;

pub fn folder() -> PathBuf {
    let dir = std::env::temp_dir().join(format!("mio-test-{}", Id::new()));
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// 北京时间的某一刻
pub fn at(day: &str, minute: i64) -> Moment { Day::parse(day).unwrap().at(minute, &(|_: Moment| 28_800)) }

pub fn app_in(dir: PathBuf, day: &str, minute: i64) -> App {
    let real = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs() as i64;
    App::load(Store::new(dir), Rc::new(|_: Moment| 28_800), at(day, minute) - real, vec!["zh-CN".into()]).unwrap()
}
pub fn app() -> App { app_in(folder(), "2026-12-27", 15 * 60) }

/// 走完“点加号、填好、点添加”
pub fn put(a: &mut App, name: &str, price: &str, day: &str) -> Id {
    let d = a.draft(name, None, None);
    a.start(d, AT);
    a.typed(AT, Page::New, Slot::Amount, price);
    a.set_date(AT, Page::New, Day::parse(day).unwrap());
    let id = a.editing(AT, Page::New).unwrap().id;
    a.finish(AT);
    id
}
fn sub(a: &App, id: Id) -> &Subscription { a.db.sub(id).unwrap() }
fn stored(a: &App) -> Database { Database::decode(&fs::read(a.store.file()).unwrap()).unwrap() }
fn toast(a: &App) -> &str { a.panel.toast.as_ref().map_or("", |t| &t.text) }

#[test]
fn add_and_undo() {
    let mut a = app();
    assert!(a.fresh);
    a.add(AT);
    assert_eq!(a.panel.top(), Some(Page::Add));
    let id = put(&mut a, "Netflix", "15.49", "2027-01-03");
    assert_eq!((a.panel.pages.len(), toast(&a), sub(&a, id).icon.as_deref()), (0, "已添加 Netflix", None));
    assert_eq!(brand(sub(&a, id)).unwrap().key, "netflix");
    assert_eq!(stored(&a).subscriptions.len(), 1);
    assert!(a.joyful && a.saved && a.panel.reveal.is_some());
    assert!(a.undo_last(AT) && a.subs().is_empty() && stored(&a).subscriptions.is_empty());
    assert!(!a.undo_last(AT));
}

#[test]
fn half_filled_draft_waits() {
    let mut a = app();
    let d = a.draft("健身房", None, None);
    a.push(AT, Page::Add);
    a.start(d, AT);
    a.finish(AT);
    assert_eq!(a.panel.top(), Some(Page::New), "没填日期不能添加");
    a.typed(AT, Page::New, Slot::Amount, "30.5x");
    assert_eq!(a.panel.pages[1].typed(Slot::Amount), Some("30.5x"));
    a.left(AT, Page::New, Slot::Amount);
    assert_eq!(a.panel.pages[1].typed(Slot::Amount), Some("30.5x"), "填错的留着给人看");
    a.typed(AT, Page::New, Slot::Amount, "300");
    a.left(AT, Page::New, Slot::Amount);
    assert_eq!(a.panel.pages[1].typed(Slot::Amount), None);
    // 收起面板再打开，接着填；关掉以后点加号也一样
    a.rest();
    assert!(a.panel.pages.is_empty() && a.panel.draft.is_none());
    a.add(AT);
    assert_eq!((a.panel.top(), a.panel.draft.as_ref().unwrap().sub.amount), (Some(Page::New), Amount::from(300)));
    a.pop(AT);
    a.pop(AT);
    a.rest();
    a.add(AT);
    assert_eq!((a.panel.top(), a.panel.draft.is_none()), (Some(Page::Add), true), "自己退出来的就是不要了");
}

#[test]
fn few_words_in_search_wait_ten_minutes() {
    let mut a = app();
    a.push(AT, Page::Add);
    a.panel.query = "net".into();
    a.rest();
    assert!(a.panel.resume());
    assert_eq!((a.panel.top(), &*a.panel.query), (Some(Page::Add), "net"));
    a.rest();
    a.add(AT);
    assert_eq!(&*a.panel.query, "", "点加号是要加新的，不接着搜");
}

#[test]
fn typing_saves_later_and_only_good_values() {
    let mut a = app();
    let id = put(&mut a, "Netflix", "15.49", "2027-01-03");
    a.push(AT, Page::Edit(id));
    a.typed(AT, Page::Edit(id), Slot::Amount, "16");
    assert_eq!((sub(&a, id).amount, stored(&a).subscriptions[0].amount), (Amount::from(16), money::parse("15.49").unwrap()));
    a.tick(now() + 1.0);
    assert_eq!(stored(&a).subscriptions[0].amount, Amount::from(16));
    a.typed(AT, Page::Edit(id), Slot::Amount, "abc");
    a.typed(AT, Page::Edit(id), Slot::Name, "  ");
    assert_eq!((sub(&a, id).amount, &*sub(&a, id).name), (Amount::from(16), "Netflix"));
    a.left(AT, Page::Edit(id), Slot::Amount);
    assert_eq!(a.panel.pages[0].typed(Slot::Amount), None);
    a.typed(AT, Page::Edit(id), Slot::Count, "2");
    a.typed(AT, Page::Edit(id), Slot::Count, "200");
    assert_eq!(sub(&a, id).cycle, Cycle::new(2, Unit::Month));
    // 收起面板时，还没落盘的马上写
    a.typed(AT, Page::Edit(id), Slot::Name, "Netflix 家庭");
    a.rest();
    assert_eq!(&*stored(&a).subscriptions[0].name, "Netflix 家庭");
}

#[test]
fn stamp_then_act() {
    let mut a = app();
    let id = put(&mut a, "Claude", "20", "2026-12-28");
    assert_eq!(a.due_count(), 1);
    a.press(id, Paw::Paid, AT);
    a.press(id, Paw::Seen, AT);
    assert_eq!((a.stamp, a.due_count()), (Some((id, Paw::Paid)), 1));
    a.tick(now() + 1.0);
    assert!(matches!(sub(&a, id).status(a.today), Status::Paid(..)) && a.stamp.is_none());
    assert_eq!(toast(&a), "12月28日这期已付");
    a.undo_last(AT);
    a.press(id, Paw::Seen, AT);
    a.tick(now() + 1.0);
    assert!(matches!(sub(&a, id).status(a.today), Status::Handled(_)));
    a.undo_last(AT);
    assert!(a.is_due(sub(&a, id)));
}

#[test]
fn snooze_and_old_notes() {
    let mut a = app();
    let id = put(&mut a, "Claude", "20", "2026-12-29");
    let until = at("2026-12-28", 9 * 60);
    a.snooze(id, Some(Day::parse("2026-12-30").unwrap()), until, Some(AT));
    assert!(sub(&a, id).snooze.is_none(), "不是这一期的，不理");
    a.snooze(id, None, until, Some(AT));
    assert_eq!(toast(&a), "明天 9:00 再提醒");
    a.undo_last(AT);
    assert!(sub(&a, id).snooze.is_none());
}

#[test]
fn unsubscribe_revive_delete() {
    let mut a = app();
    let id = put(&mut a, "Claude", "20", "2026-12-29");
    a.push(AT, Page::Edit(id));
    a.ask_unsubscribe(id, AT);
    let ask = a.panel.ask.clone().unwrap();
    assert_eq!((ask.choices.len(), &*ask.title), (3, "已经退订 Claude 了吗？"));
    (ask.choices[1].act)(&mut a);
    assert!(matches!(a.orders[..], [Order::Visit(_)]));
    (ask.choices[0].act)(&mut a);
    assert_eq!((toast(&a), a.ended().len(), a.panel.pages.len()), ("一年少花 $240.00", 1, 0));
    a.undo_last(AT);
    assert_eq!(a.ended().len(), 0);
    a.unsubscribe(id, AT);
    a.revive(id, AT);
    assert_eq!((a.active().len(), toast(&a)), (1, "Claude 已重新启用"));
    a.push(Where::Window, Page::Edit(id));
    a.delete(id, AT);
    assert!(a.subs().is_empty() && a.window.pages.is_empty() && !a.undo_last(AT));
}

#[test]
fn groups() {
    let mut a = app();
    let (x, y) = (put(&mut a, "Claude", "20", "2026-12-29"), put(&mut a, "Netflix", "10", "2027-01-05"));
    let page = Page::Edit(x);
    a.push(AT, page);
    a.start_group(AT, page);
    a.name_group(AT, page, "人工智能");
    assert_eq!(&*sub(&a, x).group, "人工智能");
    a.end_group(AT, page, false);
    assert_eq!(&*sub(&a, x).group, "", "按 Esc 就是不要了");
    a.start_group(AT, page);
    a.name_group(AT, page, "一二三四五六七八九十一二三四");
    a.end_group(AT, page, true);
    assert_eq!(&*sub(&a, x).group, "一二三四五六七八九十一二");
    a.rename_group(false, "一二三四五六七八九十一二", "AI");
    a.choose_group(AT, Page::Edit(y), "AI");
    assert_eq!(a.groups(), ["AI"]);
    a.dissolve(false, "AI", AT);
    assert!(a.groups().is_empty());
    a.change(y, false, |s| s.group = "娱乐".into());
    a.undo_last(AT);
    assert_eq!((&*sub(&a, x).group, &*sub(&a, y).group), ("AI", "娱乐"), "后来改过的不动");
    a.choose_group(AT, Page::Edit(x), "AI");
    assert_eq!(&*sub(&a, x).group, "", "再点一下取消");
}

#[test]
fn cards() {
    let mut a = app();
    let id = put(&mut a, "Claude", "20", "2026-12-29");
    a.push(AT, Page::Edit(id));
    a.add_card(AT);
    let page = Page::Card(None);
    a.choose_brand(AT, None, Some("visa"));
    a.typed_card(AT, None, Slot::Tail, "4111 1111 1111 1234");
    assert_eq!(a.panel.sheet(page).unwrap().typed(Slot::Tail), Some("1234"), "只留末四位");
    a.start_group(AT, page);
    a.name_group(AT, page, "招商银行 4111 1111 1111 1234");
    assert_eq!(a.group_of(AT, page), "招商银行 1234", "分组名里粘了整个卡号");
    a.end_group(AT, page, false);
    a.typed_card(AT, None, Slot::Tail, "abc");
    assert_eq!(a.panel.card.as_ref().unwrap().last4(), "1234");
    a.finish_card(AT);
    let card = a.db.cards[0].id;
    assert_eq!((sub(&a, id).card, a.panel.top()), (Some(card), Some(Page::Edit(id))));
    // 改到一半的末四位不存
    let page = Page::Card(Some(card));
    a.push(AT, page);
    a.typed_card(AT, Some(card), Slot::Tail, "56");
    assert_eq!((a.db.cards[0].last4(), a.panel.sheet(page).unwrap().typed(Slot::Tail)), ("1234", Some("56")));
    a.typed_card(AT, Some(card), Slot::Tail, "5678");
    assert_eq!(a.db.cards[0].last4(), "5678");
    a.delete_card(card, AT);
    assert!(a.db.cards.is_empty() && sub(&a, id).card.is_none() && a.panel.sheet(page).is_none());
    a.undo_last(AT);
    assert_eq!((a.db.cards.len(), sub(&a, id).card), (1, Some(card)));
    // 同一张卡再加一次，用原来那张
    a.panel.wipe();
    a.add_card(AT);
    a.choose_brand(AT, None, Some("visa"));
    a.typed_card(AT, None, Slot::Tail, "5678");
    a.finish_card(AT);
    assert_eq!((a.db.cards.len(), toast(&a)), (1, "已经有这张卡了"));
    // 自己写的种类
    a.add_card(AT);
    a.choose_brand(AT, None, None);
    a.typed_card(AT, None, Slot::Name, "PayPal");
    a.finish_card(AT);
    assert_eq!((a.db.cards[1].brand(), a.db.cards[1].kind, toast(&a)), ("PayPal", None, "已添加 PayPal"));
    a.undo_last(AT);
    assert_eq!(a.db.cards.len(), 1);
    a.db.cards.push(Card::new("visa", Some(Kind::Debit), "9999", ""));
    a.pay_with(id, a.db.cards[1].id, AT);
    a.undo_last(AT);
    assert_eq!(sub(&a, id).card, Some(card));
}

#[test]
fn backup_and_restore() {
    let mut a = app();
    let id = put(&mut a, "Claude", "20", "2026-12-29");
    a.set(|s| s.mail_account = Some("me@example.com".into()));
    let file = a.export();
    assert!(!file.contains("example.com"));
    a.delete(id, AT);
    put(&mut a, "Netflix", "10", "2027-01-05");
    a.push(Where::Window, Page::Edit(a.subs()[0].id));
    a.offer(file.as_bytes(), AT);
    let ask = a.panel.ask.clone().unwrap();
    assert_eq!(&*ask.text, "备份里有 1 个，现在有 1 个。替换前会先把现在的留一份。");
    (ask.choices[1].act)(&mut a);
    assert_eq!((a.subs()[0].id, a.settings().mail_account.as_deref(), a.window.pages.len(), toast(&a)), (id, Some("me@example.com"), 0, "已导入 1 个订阅"));
    let kept = fs::read_dir(a.store.backups()).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().starts_with("before-import-")).count();
    assert_eq!(kept, 1);
    a.offer(b"{}", AT);
    assert_eq!(toast(&a), "这不是 Mio 的备份文件");
    a.offer(br#"{"version": 99, "subscriptions": []}"#, AT);
    assert_eq!(toast(&a), "这份备份来自更新版本的 Mio，请先更新");
}

#[test]
fn trouble_when_disk_refuses() {
    let dir = folder();
    let mut a = app_in(dir.clone(), "2026-12-27", 900);
    put(&mut a, "Claude", "20", "2026-12-29");
    // 备份文件夹的位置被一个文件占着，就写不进去
    fs::rename(dir.join("Backups"), dir.join("old")).unwrap();
    fs::write(dir.join("Backups"), "x").unwrap();
    a.set(|s| s.show_count = true);
    assert!(!a.saved);
    a.tick(now() + 0.01);
    assert!(toast(&a).starts_with("没有存上："), "{}", toast(&a));
    // 磁盘好了，退出前再试一次就存上了
    fs::rename(dir.join("Backups"), dir.join("file")).unwrap();
    assert!(!stored(&a).settings.show_count);
    a.flush();
    assert!(stored(&a).settings.show_count);
}

#[test]
fn restore_cuts_old_ties() {
    let mut a = app();
    let id = put(&mut a, "Claude", "20", "2026-12-29");
    let file = a.export();
    a.handle(id, None, Some(AT));
    a.push(AT, Page::Edit(id));
    a.offer(file.as_bytes(), Where::Window);
    let ask = a.window.ask.clone().unwrap();
    (ask.choices[1].act)(&mut a);
    assert!(a.panel.pages.is_empty() && !a.undo_last(AT) && sub(&a, id).handled.is_none());
}

#[test]
fn restore_brings_its_own_filter() {
    let mut a = app();
    let file = a.export();
    a.set_primary_only(false);
    a.offer(file.as_bytes(), Where::Window);
    let ask = a.window.ask.clone().unwrap();
    (ask.choices[1].act)(&mut a);
    assert!(a.settings().primary_only && a.mail.primary_only);
}

#[test]
fn restore_unties_half_filled_card() {
    let mut a = app();
    let id = put(&mut a, "Claude", "20", "2026-12-29");
    let file = a.export();
    a.push(AT, Page::Edit(id));
    a.add_card(AT);
    a.choose_brand(AT, None, Some("visa"));
    a.typed_card(AT, None, Slot::Tail, "1234");
    a.offer(file.as_bytes(), Where::Window);
    let ask = a.window.ask.clone().unwrap();
    (ask.choices[1].act)(&mut a);
    assert_eq!(a.panel.top(), Some(Page::Card(None)));
    a.finish_card(AT);
    assert_eq!((a.db.cards.len(), sub(&a, id).card), (1, None));
}

#[test]
fn export_leaves_neighbours_alone() {
    let (a, dir) = (app(), folder());
    a.export_to(&dir.join("Mio.json")).unwrap();
    a.export_to(&dir.join("Mio.json")).unwrap();
    assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
    assert!(a.export_to(&dir.join("没有这个文件夹").join("Mio.json")).is_err());
}

#[test]
fn merged_note_drops_what_is_settled() {
    let (mut a, id) = due_app(9 * 60);
    let first = a.duty(Scene::default()).now;
    a.present(a.note(&first).unwrap());
    a.rise(0.0);
    run(&mut a, 0.6);
    let other = put(&mut a, "iCloud+", "9.99", "2026-12-26");
    let more = [mio_core::reminders::Reminder { subscription: other, charge: sub(&a, other).next(a.today), date: a.now(), reached: None }];
    a.present(a.note(&more).unwrap());
    // 收起的这一会儿里，在面板上点了“知道了”
    a.handle(id, None, None);
    a.handle(other, None, None);
    run(&mut a, 0.5);
    assert!(a.show.is_none());
}

#[test]
fn settings_follow() {
    let mut a = app();
    a.set(|s| s.remind_at = 420);
    a.set_quiet(false);
    a.set(|s| s.remind_at = 420);
    a.set_quiet(true);
    assert_eq!(a.settings().remind_at, 540);
    a.toggle_default("month", 7);
    assert_eq!(a.draft("x", None, None).sub.leads, [7, 3, 1]);
    a.toggle_default("month", 3);
    assert_eq!(a.settings().leads["month"], [7, 1]);
}

#[test]
fn newer_file_is_left_alone() {
    let dir = folder();
    let raw = br#"{"version": 99, "subscriptions": []}"#;
    fs::write(dir.join("mio.json"), raw).unwrap();
    let r = App::load(Store::new(&dir), Rc::new(|_: Moment| 0), 0, vec![]);
    assert!(matches!(r, Err(Source::Newer)));
    assert_eq!(fs::read(dir.join("mio.json")).unwrap(), raw);
}

/// 每天九点提醒、提前三天和一天的一条，加上它的扣款日
fn due_app(minute: i64) -> (App, Id) {
    let mut a = app_in(folder(), "2026-12-24", 12 * 60);
    let id = put(&mut a, "Claude Pro", "20", "2026-12-28");
    a.change(id, false, |s| s.leads = vec![3, 1]);
    a.shift += at("2026-12-25", minute) - at("2026-12-24", 12 * 60);
    a.refresh_day();
    (a, id)
}
fn run(a: &mut App, seconds: f64) { while let Some(t) = a.soonest().filter(|t| *t <= now() + seconds) { std::thread::sleep(std::time::Duration::from_secs_f64((t - now()).max(0.0))); a.tick(now()); } }

#[test]
fn alarm_rings_or_holds() {
    let free = Scene::default();
    let (mut a, id) = due_app(8 * 60 + 59);
    assert_eq!(a.duty(free), Duty { now: vec![], next: at("2026-12-25", 9 * 60), held: false });
    assert_eq!(a.spare(false), Some(at("2026-12-25", 9 * 60) + 45));
    a.shift += 60;
    let d = a.duty(free);
    assert_eq!((d.now.len(), d.held, d.next), (1, false, at("2026-12-26", 0)));
    // 锁着、面板开在别的页面，都先不弹；全屏时隔一会儿看一次
    assert_eq!(a.duty(Scene { locked: true, ..free }), Duty { now: vec![], next: at("2026-12-26", 0), held: true });
    assert_eq!(a.duty(Scene { sight: Sight::Away, ..free }).held, true);
    let full = a.duty(Scene { full: true, ..free });
    assert!(full.held && full.next - a.now() <= 30);
    // 要退出了，压着的马上补
    assert!(a.spare(true).unwrap() - a.now() <= 61);
    // 首页看到了就不再弹
    assert_eq!(a.duty(Scene { sight: Sight::Home, ..free }).now, vec![]);
    assert_eq!((sub(&a, id).told.map(|t| t.on), a.duty(free).next), (Day::parse("2026-12-25"), at("2026-12-26", 0)));
}

#[test]
fn covered_card_is_not_told() {
    let (mut a, id) = due_app(9 * 60);
    let due = a.duty(Scene::default()).now;
    let note = a.note(&due).unwrap();
    a.present(note);
    a.rise(20.0);
    a.covered = true;
    run(&mut a, 1.0);
    assert!(sub(&a, id).told.is_none(), "锁着屏，字没人看见");
    a.covered = false;
    a.reveal();
    run(&mut a, 1.0);
    assert!(sub(&a, id).told.is_some());
}

#[test]
fn unspoken_mail_survives_restart() {
    let mut a = app();
    a.mail.file = a.store.folder.join("mail.json");
    let one = |id: u32| format!(r#"{{"id":{id},"thread":"{id}","from":"Chase","address":"a@example.com","subject":"账单","snippet":"","date":{},"unread":true}}"#, a.now());
    fs::write(&a.mail.file, format!(r#"{{"account":"me@example.com","validity":7,"next":9,"untold":[8],"letters":[{},{}]}}"#, one(8), one(7))).unwrap();
    a.set(|s| s.mail_account = Some("me@example.com".into()));
    a.start_mail();
    assert!(a.has_fresh() && a.greet(Scene::default()).is_none(), "先核对一遍，在手机上读过的就不说了");
    a.save_mail();
    assert!(fs::read_to_string(&a.mail.file).unwrap().contains(r#""untold":[8]"#));
    // 一直没连上，就核对不了，先不说；连上了才说
    a.tick(now() + 11.0);
    assert!(a.has_fresh() && a.greet(Scene::default()).is_none());
    a.mail_news(1, News::State(man::State::Live));
    a.tick(now() + 1.5);
    assert!(a.greet(Scene::default()).is_some_and(|n| n.letters.len() == 1));
    a.flush();
    assert!(fs::read_to_string(&a.mail.file).unwrap().contains(r#""untold":[]"#));
}

#[test]
fn renumbered_mail_starts_over() {
    let mut a = app();
    let letter = |id: u32| format!(r#"{{"id":{id},"thread":"{id}","from":"Chase","address":"a@example.com","subject":"账单","snippet":"","date":{},"unread":true}}"#, a.now());
    let shelf = |validity: u32| Shelf::from_json(&format!(r#"{{"account":"me@example.com","validity":{validity},"next":9,"letters":[{}]}}"#, letter(8))).unwrap();
    let (old, same, new) = (shelf(7), shelf(7), shelf(8));
    let first = old.letters.clone();
    a.mail_news(0, News::Shelf(old, first));
    assert!(a.has_fresh());
    a.mail_news(0, News::Shelf(same, vec![]));
    assert!(a.has_fresh());
    a.mail_news(0, News::Shelf(new, vec![]));
    assert!(!a.has_fresh(), "编号一样，已经是另一封信了");
}

#[test]
fn leave_for_pictures_is_per_letter() {
    let letter = |source: Origin| {
        let mut b = Block::default();
        (b.kind, b.pictures) = (What::Image, vec![Picture::new(source)]);
        let mut all = Body::default();
        all.blocks.push(b);
        all
    };
    let web = |s: &str| Album::new(&letter(Origin::Web(site(s).unwrap().into())), false);
    let own = Album::new(&letter(Origin::Part(PicturePart { number: "2".into(), id: "a@x".into(), encoding: "BASE64".into(), size: 9, name: String::new(), attached: false })), false);
    assert!(web("https://example.com/a.png").is_like(&web("https://example.com/a.png")));
    assert!(!own.is_like(&web("https://example.com/a.png")) && !web("https://example.com/b.png").is_like(&web("https://example.com/a.png")));
}

/// 照截图填好的一格，打第一个字时小点没了，但还得是同一格，不然接着打的字就丢了
#[test]
fn filled_field_stays_itself() {
    let mut a = app();
    let d = a.draft("Netflix", None, None);
    a.start(d, AT);
    let bill = Bill { name: "Netflix".into(), amount: Amount::read("20"), currency: Some("USD"), ..Bill::default() };
    let draft = a.panel.draft.as_mut().unwrap();
    (draft.sub.amount, draft.priced, draft.bill) = (Amount::read("20").unwrap(), true, Some(bill));
    let tag = crate::ui::node::text("").tag((Page::New, Slot::Amount)).tag;
    fn field(n: &crate::ui::node::Node, tag: Option<u64>) -> Option<u64> { if n.tag == tag { Some(n.id) } else { n.kids.iter().find_map(|k| field(k, tag)) } }
    let look = |a: &App| { let mut n = crate::views::panel(a); n.number(1); field(&n, tag).unwrap() };
    let before = look(&a);
    a.typed(AT, Page::New, Slot::Amount, "3");
    assert_eq!(look(&a), before);
}

#[test]
fn night_waits_for_morning() {
    let (mut a, id) = due_app(22 * 60 + 58);
    a.reminded(None, None);
    a.snooze(id, None, a.now() + 180, None);
    a.shift += 240;
    let d = a.duty(Scene::default());
    assert_eq!((d.now.len(), d.held, d.next), (0, false, at("2026-12-26", 0)));
    assert_eq!(a.spare(false), Some(at("2026-12-26", 8 * 60 + 30) + 45));
    assert_eq!(a.spare(true), Some(at("2026-12-26", 8 * 60 + 30) + 45));
    a.shift += 3600;
    assert_eq!(a.duty(Scene::default()).next, at("2026-12-26", 8 * 60 + 30));
}

#[test]
fn note_says_and_does() {
    let (mut a, id) = due_app(9 * 60);
    let list = a.duty(Scene::default()).now;
    let note = a.note(&list).unwrap();
    assert_eq!((&*note.title, &note.lines[..]), ("Claude Pro 3 天后扣款", &["$20.00".to_string()][..]));
    a.present(note.clone());
    a.rise(300.0);
    assert!(a.duty(Scene::default()).now.is_empty(), "正亮着的不再弹一张");
    assert_eq!(sub(&a, id).told, None, "还没展开，不算提醒过");
    run(&mut a, 0.6);
    assert_eq!((a.show.as_ref().unwrap().phase, sub(&a, id).told.map(|t| t.on)), (Phase::Open, Day::parse("2026-12-25")));
    a.note_seen();
    assert_eq!(sub(&a, id).handled, Day::parse("2026-12-28"));
    run(&mut a, 0.5);
    assert!(a.show.is_none());
    // 样品不碰数据，正亮着时来了真的就换成真的
    let demo = a.sample().unwrap();
    a.present(demo);
    a.rise(300.0);
    a.note_paid();
    assert_eq!(sub(&a, id).paid, None);
}

#[test]
fn sample_without_subscriptions() {
    let mut a = app_in(folder(), "2026-12-24", 12 * 60);
    a.present(a.sample().unwrap());
    let note = &a.show.as_ref().unwrap().note;
    assert_eq!((note.title.as_str(), note.icon.as_ref().unwrap().1.as_str(), note.demo), ("示例订阅 明天扣款", "示例订阅", true));
    a.rise(300.0);
    a.note_paid();
    assert!(a.db.subscriptions.is_empty());
}

#[test]
fn notes_merge() {
    let (mut a, _) = due_app(9 * 60);
    let first = a.duty(Scene::default()).now;
    a.present(a.note(&first).unwrap());
    a.rise(0.0);
    run(&mut a, 0.6);
    let id = put(&mut a, "iCloud+", "9.99", "2026-12-26");
    let c = sub(&a, id).next(a.today);
    let more = [mio_core::reminders::Reminder { subscription: id, charge: c, date: a.now(), reached: None }];
    a.present(a.note(&more).unwrap());
    run(&mut a, 0.5);
    let s = a.show.as_ref().unwrap();
    assert_eq!((s.phase, &*s.note.title, s.note.lines.len()), (Phase::Hidden, "2 个订阅快扣款了", 2));
    assert!(s.note.lines[0].starts_with("iCloud+ 明天扣款，$9.99"));
}

#[test]
fn half_swapped_note_goes_away() {
    let (mut a, _) = due_app(9 * 60);
    a.present(a.sample().unwrap());
    a.rise(0.0);
    run(&mut a, 0.6);
    let due = a.duty(Scene::default()).now;
    a.present(a.note(&due).unwrap());
    run(&mut a, 0.1);
    a.fold();
    run(&mut a, 0.6);
    assert!(a.show.is_none(), "正换着内容就打开了面板，新的那张不该再冒出来");
    assert_eq!(a.duty(Scene::default()).now.len(), 1, "没说成的，回头还要说");
}

#[test]
fn toast_says_and_does() {
    let press = |which: &str, wait: i64| {
        let (mut a, id) = due_app(9 * 60);
        let list = a.duty(Scene::default()).now;
        let note = a.note(&list).unwrap();
        let acts = a.toast_acts(&note);
        assert_eq!(acts.iter().map(|x| x.0).collect::<Vec<_>>(), ["知道了", "已付", "2 小时后", "明天再提醒"]);
        a.shift += wait;
        let words = acts.into_iter().find(|x| x.0 == which).map_or("open".into(), |x| x.1);
        a.clicked(&words);
        (sub(&a, id).clone(), a.orders.iter().any(|o| matches!(o, Order::Home)))
    };
    let day = Day::parse("2026-12-28");
    let (s, open) = press("知道了", 0);
    assert_eq!((s.handled, s.paid, open), (day, None, false));
    let (s, open) = press("已付", 0);
    assert_eq!((s.handled, s.paid, open), (None, day, false));
    assert_eq!(press("2 小时后", 0).0.snooze.map(|z| z.until), Some(at("2026-12-25", 11 * 60)));
    assert_eq!(press("明天再提醒", 0).0.snooze.map(|z| z.until), Some(at("2026-12-26", 9 * 60)));
    // 点在按钮外面，只打开面板
    let (s, open) = press("", 0);
    assert_eq!((s.handled, s.snooze, open), (None, None, true));
    // 过了这一期才点，不动下一期
    let (s, _) = press("知道了", 5 * 86_400);
    assert_eq!(s.handled, None);
    // 来不及推迟了，打开面板让人看见
    let (s, open) = press("明天再提醒", 3 * 86_400);
    assert_eq!((s.snooze, open), (None, true));
    // 送回来的话认不得，也只是打开面板
    let (mut a, _) = due_app(9 * 60);
    a.clicked("ok|不是编号|2026-12-28");
    let words = format!("以后才有的|{}|2026-12-28", a.subs()[0].id);
    a.clicked(&words);
    assert!(a.subs()[0].snooze.is_none());
    assert_eq!((a.subs().iter().all(|s| s.handled.is_none()), a.orders.len()), (true, 2));
    // 样品不带按钮
    assert!(a.toast_acts(&a.sample().unwrap()).is_empty());
}

/// 界面上的每句话，四种译文里都有，占位的个数也对得上
fn bill(name: &str) -> Bill { Bill { name: name.into(), amount: Amount::read("20"), currency: Some("USD"), cycle: Some(Cycle::MONTHLY), day: Day::parse("2027-01-03"), ..Bill::default() } }
/// 开始看，看完了
fn read(a: &mut App, bills: Vec<Bill>) {
    let turn = a.start_scan(AT);
    a.seen(turn, Seen::Bills(bills));
    run(a, 0.7);
}

#[test]
fn a_shot_fills_the_form() {
    let mut a = app();
    let turn = a.start_scan(AT);
    assert_eq!((a.panel.top(), a.scan.reading), (Some(Page::Add), Some(AT)));
    a.seen(turn, Seen::Bills(vec![bill("Netflix")]));
    assert!(a.scan.reading.is_some(), "太快了也要露半秒");
    run(&mut a, 0.7);
    assert_eq!((a.panel.top(), a.scan.reading, a.scan.lit), (Some(Page::New), None, true));
    let d = a.panel.draft.clone().unwrap();
    assert_eq!((&*d.sub.name, d.sub.amount, &*d.sub.currency, d.sub.anchor, d.sub.icon.as_deref()), ("Netflix", Amount::read("20").unwrap(), "USD", Day::parse("2027-01-03").unwrap(), Some("netflix")));
    assert!(a.is_ready(AT) && a.missing(&d).is_empty() && a.subs().is_empty(), "填好了，但还没存");
    a.finish(AT);
    assert_eq!((a.subs().len(), a.panel.pages.len()), (1, 0));
}

#[test]
fn unsure_things_stay_empty() {
    let mut a = app();
    let offer = |n: &str, cycle| Offer { amount: Amount::read(n).unwrap(), currency: None, cycle };
    let year = Cycle { count: 1, unit: Unit::Year };
    read(&mut a, vec![Bill { name: "Foo".into(), amounts: vec![offer("9.9", Some(Cycle::MONTHLY)), offer("99", Some(year)), offer("5", None)], ..Bill::default() }]);
    let lacks = |a: &App| a.missing(a.panel.draft.as_ref().unwrap()).join(" ");
    assert_eq!(lacks(&a), "金额 扣款周期 扣款日");
    a.take_offer(AT, offer("99", Some(year)));
    assert_eq!((lacks(&a), a.editing(AT, Page::New).unwrap().cycle), ("货币 扣款日".to_owned(), year));
    a.take_offer(AT, offer("5", None));
    assert_eq!(lacks(&a), "货币 扣款周期 扣款日", "上一个金额带来的周期不能沿用");
    a.set_currency(AT, Page::New, "CNY");
    a.set_cycle(AT, Page::New, Cycle::MONTHLY, false);
    a.set_date(AT, Page::New, Day::parse("2027-01-09").unwrap());
    assert!(a.is_ready(AT));
    a.take_offer(AT, offer("99", Some(year)));
    assert!(a.is_ready(AT), "自己选过的货币一直认");
}

#[test]
fn several_in_one_shot() {
    let mut a = app();
    read(&mut a, vec![bill("Netflix"), bill("Spotify")]);
    assert_eq!((a.panel.top(), a.panel.found.len()), (Some(Page::Found), 2));
    let b = a.panel.found[0].bill.clone();
    a.fill_from(&b, Some(0), AT);
    a.finish(AT);
    assert_eq!((a.panel.top(), a.panel.found[0].added, toast(&a)), (Some(Page::Found), true, "已添加 Netflix"));
    a.undo_last(AT);
    assert!(!a.panel.found[0].added && a.subs().is_empty(), "撤销了就还能再加");
    for i in 0..2 {
        let b = a.panel.found[i].bill.clone();
        a.fill_from(&b, Some(i), AT);
        a.finish(AT);
    }
    assert_eq!((a.panel.top(), a.panel.found.len(), a.subs().len()), (None, 0, 2), "加完了回到列表");
}

#[test]
fn a_shot_that_says_nothing() {
    let mut a = app();
    read(&mut a, vec![]);
    assert_eq!((a.panel.top(), a.scan.miss), (Some(Page::Add), Some(Miss::Nothing)));
    let turn = a.start_scan(AT);
    assert_eq!(a.scan.miss, None);
    a.seen(turn, Seen::Blind);
    run(&mut a, 0.7);
    assert_eq!(a.scan.miss, Some(Miss::Blind));
    a.back(AT);
    assert_eq!(a.scan.miss, None);
    read(&mut a, vec![Bill { stopped: true, ..bill("Netflix") }]);
    assert_eq!(a.panel.ask.as_ref().unwrap().title, "这个订阅不会再扣款了");
    let ask = a.panel.ask.take().unwrap();
    (ask.choices[0].act)(&mut a);
    assert_eq!(a.panel.top(), Some(Page::New));
}

#[test]
fn going_elsewhere_stops_reading() {
    let mut a = app();
    let turn = a.start_scan(AT);
    a.orders.clear();
    a.push(AT, Page::Card(None));
    assert!(a.scan.reading.is_none() && a.orders.iter().any(|o| matches!(o, Order::Halt(t) if *t == turn)));
    a.seen(turn, Seen::Bills(vec![bill("Netflix")]));
    run(&mut a, 0.7);
    assert_eq!(a.panel.top(), Some(Page::Card(None)), "晚回来的不算");
    // 再看一张，上一张的结果也不算
    a.back(AT);
    let old = a.start_scan(AT);
    a.start_scan(AT);
    a.seen(old, Seen::Bills(vec![bill("Netflix")]));
    run(&mut a, 0.7);
    assert!(a.scan.reading.is_some());
}

#[test]
fn read_while_put_away() {
    let mut a = app();
    let turn = a.start_scan(AT);
    a.rest();
    assert!(a.scan.reading.is_some(), "收起面板接着看");
    a.seen(turn, Seen::Bills(vec![bill("Netflix")]));
    run(&mut a, 0.7);
    assert!(a.panel.pages.is_empty() && a.panel.has_kept());
    a.resume();
    assert_eq!((a.panel.top(), &*a.panel.draft.as_ref().unwrap().sub.name), (Some(Page::New), "Netflix"));
    a.back(AT);
    a.back(AT);
    let turn = a.start_scan(AT);
    a.rest();
    a.resume();
    assert_eq!((a.panel.top(), a.scan.reading), (Some(Page::Add), Some(AT)), "没看完就回来，接着等");
    a.rest();
    a.seen(turn, Seen::Failed);
    run(&mut a, 0.7);
    a.resume();
    assert_eq!((a.panel.top(), a.scan.miss), (Some(Page::Add), Some(Miss::Failed)));
}

#[test]
fn snip_returns_where_it_was() {
    let mut a = app();
    a.push(AT, Page::Add);
    a.panel.query = "网".into();
    a.snip(AT);
    a.rest();
    assert_eq!(a.unsnip(false), Some(AT), "从添加页点的，没截也回来");
    assert_eq!((a.panel.top(), &*a.panel.query), (Some(Page::Add), "网"));
    a.back(AT);
    a.snip(AT);
    assert_eq!((a.unsnip(false), a.panel.top()), (None, None), "按快捷键来的，没截就算了");
    a.snip(AT);
    assert_eq!((a.unsnip(true), a.panel.top()), (Some(AT), Some(Page::Add)));
}

#[test]
fn cards_in_a_shot() {
    let mut a = app();
    let c = Card::new("Visa", Some(Kind::Credit), "4242", "");
    let b = Bill { cards: vec![c.clone()], ..bill("Netflix") };
    read(&mut a, vec![b.clone()]);
    assert_eq!((a.editing(AT, Page::New).unwrap().card, a.cards_seen(&b).len()), (None, 1));
    a.choose_seen(AT, &c);
    let id = a.db.cards[0].id;
    assert_eq!((a.editing(AT, Page::New).unwrap().card, a.cards_seen(&b).len()), (Some(id), 0));
    a.back(AT);
    a.back(AT);
    read(&mut a, vec![b]);
    assert_eq!(a.editing(AT, Page::New).unwrap().card, Some(id), "存过的直接选好");
}

#[test]
fn every_word_is_translated() {
    fn files(at: &std::path::Path, all: &mut Vec<std::path::PathBuf>) {
        for f in std::fs::read_dir(at).unwrap().map(|f| f.unwrap().path()) { if f.is_dir() { files(&f, all) } else if f.extension().is_some_and(|x| x == "rs") { all.push(f) } }
    }
    let here = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let (mut all, mut keys) = (vec![], std::collections::BTreeSet::new());
    for d in ["src", "../core/src"] { files(&here.join(d), &mut all); }
    for f in all.iter().filter(|f| !f.ends_with("tests.rs")) {
        for part in std::fs::read_to_string(f).unwrap().split("T!(\"").skip(1) { keys.insert(part.split('"').next().unwrap().to_owned()); }
    }
    assert!(keys.len() > 200);
    let holes = |s: &str| ["%@", "%d"].map(|h| s.matches(h).count());
    for lang in mio_core::language::Lang::ALL.into_iter().skip(1) {
        for k in &keys {
            let Some(words) = lang.look(k) else { panic!("{} 没有“{k}”", lang.title()) };
            assert_eq!(holes(k), holes(words), "{}：{k}", lang.title());
        }
    }
}

#[test]
fn update_asks_once_a_day() {
    let mut a = app();
    let file = std::env::temp_dir().join(format!("mio-update-{}", Id::new())).join("update.txt");
    a.recall_update(file.clone());
    let asked = |a: &mut App| std::mem::take(&mut a.orders).into_iter().filter(|o| *o == Order::Update(false)).count();
    a.glance_update();
    a.glance_update();
    assert_eq!(asked(&mut a), 1, "正在查，不重复查");
    for l in ["found 99.1", ""] { a.hear_update(l); }
    assert!(a.update.is_wanted() && a.update.stage == Stage::Idle);
    a.glance_update();
    a.shift += 86_300;
    a.glance_update();
    assert_eq!(asked(&mut a), 0, "一天里不再查");
    a.hush_update();
    a.shift += 200;
    a.glance_update();
    assert_eq!(asked(&mut a), 1);
    for l in ["found 99.1", ""] { a.hear_update(l); }
    assert!(!a.update.is_wanted() && a.update.found.is_some(), "点过叉的这一版不再提");
    a.recall_update(file.clone());
    assert_eq!((a.update.found.as_deref(), a.update.is_wanted()), (Some("99.1"), false), "重开以后还记得");
    a.shift -= 200_000;
    a.glance_update();
    assert_eq!(asked(&mut a), 1, "时钟往回拨过，不照旧的等");
    a.hear_update("");
    assert!(a.panel.toast.is_none() && a.update.found.is_some(), "顺便查的，没查成不打扰人");
    a.set(|s| s.auto_update = false);
    a.shift += 400_000;
    a.glance_update();
    assert_eq!(asked(&mut a), 0, "关掉了就不查");
    std::fs::write(&file, "5\n0.0.1\n0.0.1").unwrap();
    a.recall_update(file);
    assert!(a.update.found.is_none(), "已经更新过的那一版，不再说有新版");
}

#[test]
fn update_installs_or_says_why() {
    let mut a = app();
    a.recall_update(std::env::temp_dir().join(format!("mio-update-{}", Id::new())).join("update.txt"));
    let note = a.store.folder.join("updating.txt");
    std::fs::create_dir_all(&a.store.folder).unwrap();
    for l in ["found 99.1", ""] { a.check_update(Some(AT)); a.hear_update(l); }
    a.install_update(AT);
    a.hear_update("progress 0.42");
    assert_eq!((a.update.stage, std::fs::read_to_string(&note).unwrap().as_str()), (Stage::Working(42), "99.1"));
    for l in ["fail 4005", ""] { a.hear_update(l); }
    assert!(a.panel.toast.as_ref().unwrap().text.starts_with("没有更新成") && a.update.found.is_some() && !note.exists());
    // 还在下载就退出，算了；已经在换的，留着记号
    a.install_update(AT);
    a.drop_update();
    assert!(!note.exists());
    for l in ["fail 2001", ""] { a.hear_update(l); }
    a.install_update(AT);
    a.orders.clear();
    for l in ["installing", "swapped"] { a.hear_update(l); }
    a.drop_update();
    assert!(note.exists() && a.orders == [Order::Renew]);
    // 换好以后头一次打开；没换成又回来的
    assert!(a.land_update() && a.panel.toast.as_ref().unwrap().text.starts_with("没有更新成"));
    std::fs::write(&note, VERSION).unwrap();
    assert!(a.land_update() && a.panel.toast.as_ref().unwrap().text == format!("已更新到 {VERSION}"));
    assert!(!a.land_update());
}
