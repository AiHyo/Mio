//! 和 Mac 版的 InputTests.swift、CardTests.swift 一一对应
use mio_core::brands;
use mio_core::day::Day;
use mio_core::icu::Pattern;
use mio_core::money::Amount;
use mio_core::quick::QuickLine;
use mio_core::subscription::{Cycle, Unit};

const TODAY: Day = Day(20811);
fn read(s: &str) -> QuickLine { QuickLine::read(s, TODAY).unwrap() }
fn money(s: &str) -> Option<Amount> { if s.is_empty() { None } else { Amount::read(s) } }

mod 一句话 {
    use super::*;

    fn check(s: &str, name: &str, amount: &str, currency: Option<&str>, cycle: Cycle, day: &str) {
        let q = read(s);
        assert_eq!((q.name.as_str(), q.amount, q.currency, q.cycle, q.day), (name, money(amount), currency, cycle, Day::parse(day)), "{s}");
    }

    #[test]
    fn 常见写法() {
        check("健身房 300元 每季 1月19日", "健身房", "300", Some("CNY"), Cycle::QUARTERLY, "2027-01-19");
        check("Claude 20 明天", "Claude", "20", None, Cycle::MONTHLY, "2026-12-25");
        check("1Password $35.88 每年 1月9日", "1Password", "35.88", Some("USD"), Cycle::YEARLY, "2027-01-09");
        check("YouTube ₺79.99 12月26日", "YouTube", "79.99", Some("TRY"), Cycle::MONTHLY, "2026-12-26");
        assert_eq!(["健身房 300元", "Claude 20", "1Password $35.88"].map(|s| read(s).brand), [None, Some("claude"), Some("1password")]);
    }

    #[test]
    fn 英文账单() {
        check("Cursor Pro $20.00/mo Next payment January 6, 2027", "Cursor Pro", "20", Some("USD"), Cycle::MONTHLY, "2027-01-06");
        check("Notion $96 / year renews on Mar 3", "Notion", "96", Some("USD"), Cycle::YEARLY, "2027-03-03");
    }

    #[test]
    fn 繁体英文日文() {
        for (s, name, amount, currency, cycle, day) in [
            ("健身房 900台幣 每季 1月19日", "健身房", "900", Some("TWD"), Cycle::QUARTERLY, "2027-01-19"),
            ("串流 每3個月 270臺幣 後天", "串流", "270", Some("TWD"), Cycle::QUARTERLY, "2026-12-26"),
            ("Gym $30 monthly Jan 19", "Gym", "30", Some("USD"), Cycle::MONTHLY, "2027-01-19"),
            ("Gym £30 monthly 19 Jan", "Gym", "30", Some("GBP"), Cycle::MONTHLY, "2027-01-19"),
            ("Piano lessons 45 dollars every 2 weeks starting tomorrow", "Piano lessons", "45", Some("USD"), Cycle::new(2, Unit::Week), "2026-12-25"),
            ("Storage unit €120 every 6 months on the 3rd", "Storage unit", "120", Some("EUR"), Cycle::HALF_YEARLY, "2027-01-03"),
            ("Dollar Shave Club $5 a month in 10 days", "Dollar Shave Club", "5", Some("USD"), Cycle::MONTHLY, "2027-01-03"),
            ("Marvel 12", "Marvel", "12", None, Cycle::MONTHLY, ""),
            ("ジム 3000円 毎月 1月19日", "ジム", "3000", Some("JPY"), Cycle::MONTHLY, "2027-01-19"),
            ("新聞 月額1,490円 3日後", "新聞", "1490", Some("JPY"), Cycle::MONTHLY, "2026-12-27"),
            ("倉庫 ３か月ごと 9000円 明後日", "倉庫", "9000", Some("JPY"), Cycle::QUARTERLY, "2026-12-26"),
            ("牛乳 2週間ごと 800円 明日", "牛乳", "800", Some("JPY"), Cycle::new(2, Unit::Week), "2026-12-25"),
        ] {
            check(s, name, amount, currency, cycle, day);
        }
    }

    /// 搜索框里写的示范，用户照着打必须全部认得出
    #[test]
    fn 示范的写法都认得() {
        use mio_core::language::{Lang, t};
        for lang in Lang::ALL {
            lang.apply();
            let s = t("搜索，或直接写“健身房 300元 每季 1月19日”");
            let q = read(s.split(['“', '”', '「', '」']).nth(1).unwrap());
            assert!(q.name.chars().count() < 8 && !q.name.is_empty() && q.amount.is_some() && q.currency.is_some() && q.says_cycle && q.day == Day::parse("2027-01-19"), "{s} → {q:?}");
        }
    }

    #[test]
    fn 分不清的日期留空() {
        assert_eq!(["Vultr $6 1/8", "Vultr $6 1/15", "Vultr $6 25/12"].map(|s| read(s).day), [None, Day::parse("2027-01-15"), Day::parse("2026-12-25")]);
    }

    #[test]
    fn 货币() {
        for (text, code) in [
            ("NT$300", "TWD"), ("A$12", "AUD"), ("CA$12", "CAD"), ("HK$38", "HKD"), ("€9.99", "EUR"), ("£8", "GBP"), ("1200日元", "JPY"), ("30块", "CNY"), ("￥25", "CNY"), ("12美金", "USD"), ("100 TL", "TRY"),
            ("20美元", "USD"), ("美元 20", "USD"), ("30元", "CNY"), ("30人民币", "CNY"), ("9欧元", "EUR"), ("38港元", "HKD"), ("12加元", "CAD"), ("12澳元", "AUD"), ("8英镑", "GBP"), ("80里拉", "TRY"),
        ] {
            let q = read(&format!("某服务 {text}"));
            assert_eq!((q.currency, q.name.as_str()), (Some(code), "某服务"), "{text}");
        }
    }

    #[test]
    fn 每月三十一号_二月也记得住() {
        let q = QuickLine::read("健身房 300元 每月31号", Day::new(2027, 2, 10)).unwrap();
        assert_eq!((q.day, q.month_day, q.name.as_str()), (Day::parse("2027-02-28"), Some(31), "健身房"));
        assert_eq!((read("健身房 300元 每月31号").month_day, read("健身房 300元 每月31号").day), (None, Day::parse("2026-12-31")));
    }

    #[test]
    fn 别的文字里的数字() {
        assert_eq!((read("健身房 ٣天后").day, read("ジム ３０００円").amount, read("test ۱۲月۳۰日 ５").amount), (Some(TODAY + 3), money("3000"), money("5")));
    }

    #[test]
    fn 没写的不编造() {
        let bare = read("某个服务");
        assert!(bare.amount.is_none() && bare.day.is_none() && !bare.says_cycle && bare.name == "某个服务");
        assert_eq!(QuickLine::read("   ", TODAY), None);
        assert_eq!((read("2026年2月31日 A 5").day, read("A 99月99日 5").day), (Day::parse("2026-02-28"), None));
    }
}

mod 图标 {
    use super::*;

    #[test]
    fn 服务名不会误认() {
        // 名字更具体的优先
        for (name, key) in [
            ("my Notion", "notion"), ("YouTube Premium", "youtube"), ("我的GitHub账号", "github"), ("YouTube Music", "youtubemusic"), ("Apple", "apple"), ("Apple Music 家庭版", "applemusic"), ("GitHub Copilot", "copilot"),
            ("Amazon Prime Video", "primevideo"), ("爱奇艺大会员", "iqiyi"), ("B站大会员", "bilibili"), ("Google One 2TB", "googleone"), ("淘宝88VIP", "taobao"),
        ] {
            assert_eq!(brands::matching(name).map(|b| b.key), Some(key), "{name}");
        }
        for name in ["Promotion 工具", "健身房", "房租", "Maximum", "Boxing Club", "Rendering", ""] { assert!(brands::matching(name).is_none(), "{name}"); }
    }

    #[test]
    fn 图标表没有重复和坏数据() {
        let mut keys: Vec<_> = brands::ALL.iter().map(|b| b.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert!(keys.len() > 200 && keys.len() == brands::ALL.len());
        assert!(brands::ALL.iter().all(|b| b.color <= 0xFF_FFFF && b.manage.is_none_or(|m| m.starts_with("https://"))));
    }
}

mod 银行卡 {
    use mio_core::card::{Card, Kind, tail};
    use mio_core::database::Database;

    fn split(text: &str) -> String { Card::read(text).map_or("空".into(), |c| format!("{}|{}|{}|{}", c.brand(), c.kind.map_or("", Kind::key), c.last4(), c.group())) }
    fn card(brand: &str, last4: &str, group: &str) -> Card { Card::new(brand, None, last4, group) }

    #[test]
    fn 以前随手写的() {
        for (text, want) in [
            ("Visa 1234", "visa||1234|"), ("VISA ••1234", "visa||1234|"), ("Visa ending in 1234", "visa||1234|"), ("万事达 1234", "mastercard||1234|"), ("招行 Visa 信用卡 尾号1234", "visa|credit|1234|招行"),
            ("工银万事达信用卡（1234）", "mastercard|credit|1234|工银"), ("Chase Sapphire Visa xxxx-1234", "visa||1234|Chase Sapphire"), ("储蓄卡 1234", "|debit|1234|"), ("２号卡 １２３４", "２号卡||1234|"), ("信用卡", "信用卡|||"),
            ("Visa 12", "visa|||12"), ("Revisable 1234", "Revisable||1234|"),
            // 整个卡号都写上了的，也只剩最后四位
            ("6222 0212 3456 1234", "||1234|"), ("Amex 3782 822463 11234", "amex||1234|"), ("6222 0212 3456 7890 123", "||0123|"), ("Visa 4111 11** **** 1234", "visa||1234|"),
            // 旁边还有有效期、年份的，别拼到一起
            ("Visa 1234 12/28", "visa||1234|12/28"), ("Visa 1234 2028", "visa||1234|2028"), ("Visa 1234 手机 138 0000 5678", "visa||1234|手机 138 0000 5678"), ("Visa 2028", "visa||2028|"), ("Visa exp 2028", "visa|||exp 2028"),
            ("Visa 有効期限2028年12月", "visa|||有効期限2028年12月"), ("Visa 4111　1111　1111　1234", "visa||1234|"),
            // 分不清谁配谁的，不猜
            ("Visa 1234 / Mastercard 5678", "Visa 1234 / Mastercard 5678|||"), ("支付宝 138****5678", "支付宝 138****5678|||"), ("Visa 1234 • 2028", "Visa 1234 • 2028|||"),
            // 看不懂的一个字都不动
            ("  ", "空"), ("？", "？|||"), ("C++", "C++|||"), ("（备用）", "（备用）|||"), ("💳 招行 Visa 1234", "visa||1234|💳 招行"),
        ] {
            assert_eq!(split(text), want, "{text}");
        }
    }

    #[test]
    fn 只留四位数字() {
        assert_eq!(["12", "1234", "12345", "4111 1111 1111 1234", "１２３４", "ab1c2", ""].map(tail), ["12", "1234", "1234", "1234", "1234", "12", ""]);
        assert!(card("visa", "1234", "").is_complete() && card("", "1234", "").is_complete() && card("PayPal", "", "").is_complete());
        assert!(!card("", "", "").is_complete() && !card(" ", "", "").is_complete() && !card("visa", "12", "").is_complete());
        assert_eq!(["VISA", "Visa ", "万事达卡", "american express", "Visa Infinite"].map(|b| card(b, "", "").brand().to_owned()), ["visa", "visa", "mastercard", "amex", "Visa Infinite"]);
    }

    #[test]
    fn 整个卡号写在哪都存不进去() {
        let mut c = card("我的 4111 1111 1111 1234", "4111111111111234", "3782-822463-11234");
        assert_eq!([c.brand(), c.last4(), c.group()], ["我的 1234", "1234", "1234"]);
        // 网页上复制来的，隔开的不是普通空格。两串不相干的数不能拼成一个卡号
        for gap in ["\u{202F}", "\u{3000}", "\u{A0}", "–", " - ", "\u{200B}", "."] {
            c.set_group(&["我的 4111", "1111", "1111", "1234"].join(gap));
            assert_eq!(c.group(), "我的 1234", "{gap:?}");
        }
        for s in ["电话 13800001234", "1234 13800005678", "2026-12-25 1234"] {
            c.set_group(s);
            assert_eq!(c.group(), s);
        }
        let old = Database::decode(r#"{"subscriptions":[{"name":"A","anchor":"2027-01-01","card":"我家的 4111 1111 1111 1234 那张"}]}"#.as_bytes()).unwrap();
        assert!(!old.encode().contains("4111"));
    }

    #[test]
    fn 同一张只存一份_分不清的不合并() {
        let mut db = Database::default();
        let a = db.keep(&card("visa", "1234", ""));
        assert_eq!(db.keep(&Card::new("Visa", Some(Kind::Credit), "1234", "招行")), a);
        assert_ne!(db.keep(&card("mastercard", "1234", "")), a);
        assert!(db.cards.len() == 2 && db.cards[0].kind == Some(Kind::Credit) && db.cards[0].group() == "招行");
        let mut db = Database::default();
        let (a, b, c) = (db.keep(&card("visa", "1234", "招行")), db.keep(&card("visa", "1234", "工行")), db.keep(&card("visa", "1234", "")));
        assert!(a != b && b != c && a != c && db.keep(&card("visa", "1234", "工行")) == b && db.keep(&card("visa", "1234", "")) == c);
        // 存过又改过的，再存一次是另一张，编号不能撞
        let new = card("jcb", "1111", "");
        assert_eq!(db.keep(&new), new.id);
        db.cards[3].set_last4("2222");
        assert!(db.keep(&new) != new.id && db.cards.len() == 5);
    }

    /// 换格式时怎么合并，和订阅的先后没关系；有两种说法对不上的，不替人决定
    #[test]
    fn 旧文字合并成卡() {
        for (texts, want) in [
            (["Visa 1234", "招行 Visa 1234", "工行 Visa 1234"], [0, 1, 2]), (["Visa 1234", "招行 Visa 1234", "Visa 信用卡 1234"], [0, 0, 0]), (["Visa 信用卡 1234", "招行 Visa 1234", "Visa 借记卡 1234"], [0, 1, 2]),
            (["PayPal", "paypal", "招行 Visa 1234"], [0, 0, 1]), (["Visa", "招行 Visa", "Visa 1234"], [0, 1, 2]),
        ] {
            for order in [[0, 1, 2], [2, 1, 0], [1, 0, 2], [0, 2, 1], [1, 2, 0], [2, 0, 1]] {
                let list = order.map(|i| format!(r#"{{"name":"{i}","anchor":"2027-01-01","card":"{}"}}"#, texts[i])).join(",");
                let db = Database::decode(format!(r#"{{"subscriptions":[{list}]}}"#).as_bytes()).unwrap();
                let got = [0, 1, 2].map(|i| db.subscriptions.iter().find(|s| s.name == i.to_string()).unwrap().card);
                let shape = |i: usize| (0..3).find(|k| got[*k] == got[i]).unwrap();
                assert_eq!([0, 1, 2].map(shape), [0, 1, 2].map(|i| want.iter().position(|w| *w == want[i]).unwrap()), "{texts:?} {order:?}");
            }
        }
    }

    #[test]
    fn 拿去和存过的对() {
        let mut db = Database::default();
        let visa = db.keep(&Card::new("visa", Some(Kind::Credit), "1234", ""));
        db.keep(&card("mastercard", "5678", ""));
        let plain = db.keep(&card("", "9012", ""));
        let like = |db: &Database, brand, kind, last4| db.card_like(&Card::new(brand, kind, last4, "")).map(|c| c.id);
        assert_eq!([like(&db, "visa", None, "1234"), like(&db, "", None, "1234"), like(&db, "visa", None, "9012")], [Some(visa), Some(visa), Some(plain)]);
        assert_eq!([like(&db, "mastercard", None, "1234"), like(&db, "visa", None, "")], [None, None]);
        // 种类对不上的，多半是当初选错了；真有两张同号的，才靠它分
        assert_eq!(like(&db, "visa", Some(Kind::Debit), "1234"), Some(visa));
        let other = db.keep(&Card::new("visa", Some(Kind::Debit), "1234", ""));
        assert_eq!([like(&db, "visa", Some(Kind::Debit), "1234"), like(&db, "visa", Some(Kind::Credit), "1234"), like(&db, "visa", None, "1234")], [Some(other), Some(visa), None]);
    }
}

#[test]
fn 正则找到的位置按字节算() {
    let m = Pattern::new(r"(\d+)元").first("健身房💳 300元").unwrap();
    assert_eq!((m.start, m.end, m.groups), ("健身房💳 ".len(), "健身房💳 300元".len(), vec!["300元".to_owned(), "300".into()]));
}
