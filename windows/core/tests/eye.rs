//! 几遍识别合成一页
use mio_core::bills::eye::{Look, letter, merge};
use mio_core::bills::{Area, Scrap};

/// 按 10 像素高的字排一行：字母和数字宽 6，空格宽 4
fn line(x: f64, y: f64, text: &str) -> Vec<Scrap> {
    let mut at = x;
    text.split(' ')
        .map(|w| {
            let w_ = w.chars().map(|c| if c.is_ascii() { 6. } else { 14. }).sum::<f64>();
            let area = Area { x: at, y, w: w_ - 1., h: 10.5 };
            at += w_ + 4.;
            Scrap { text: w.into(), area }
        })
        .collect()
}
fn look(plain: bool, lines: &[&str]) -> Look { Look { plain, lines: lines.iter().enumerate().map(|(i, t)| line(20., 20. + 30. * i as f64, t)).collect() } }
fn read(reads: &[(bool, &str)]) -> (String, String) {
    let scan = merge(&reads.iter().map(|(p, t)| look(*p, &[t])).collect::<Vec<_>>());
    assert_eq!(scan.han.len(), 1, "{:?}", scan.han);
    (scan.han[0].text.clone(), scan.latin[0].text.clone())
}

#[test]
fn most_reads_win() {
    assert_eq!(read(&[(true, "Total $12.99"), (true, "Total $12.99"), (true, "Tota1 $12.09")]).0, "Total $12.99");
    // 拉宽的几遍只管数字
    assert_eq!(read(&[(true, "Monthly 18.00"), (true, "Monthly 13.00"), (false, "M0nthiy 18.00"), (false, "M0nthiy 18.00")]).0, "Monthly 18.00");
}

#[test]
fn a_number_seen_once_is_not_vouched_for() {
    let (text, check) = read(&[(true, "Total 12.99"), (true, "Total 13.99"), (true, "Total 14.99")]);
    assert!(text.starts_with("Total 1"), "{text}");
    assert_eq!(check, "Total ??.??");
    assert_eq!(read(&[(true, "Total 12.99"), (true, "Total 12.99")]).1, "Total 12.99");
}

#[test]
fn full_width_digits_are_not_vouched_for() {
    assert_eq!(read(&[(true, "Total １２３"), (true, "Total １２３")]), ("Total １２３".into(), "Total ???".into()));
    assert_eq!(read(&[(true, "Total １23"), (true, "Total ９23")]).1, "Total ???");
}

#[test]
fn a_pound_next_to_a_euro_stays() {
    assert_eq!(read(&[(true, "Next £10.00 (€12.00)"), (true, "Next £10.00 (€12.00)")]).0, "Next £10.00 (€12.00)");
    assert_eq!(read(&[(true, "Next £10.00"), (true, "Next £10.00"), (false, "Next €10.00")]).0, "Next €10.00");
}

#[test]
fn a_lost_digit_voids_the_number() {
    // 1 和 9 中间空出一个字的位置
    let mut words = line(20., 20., "Total 1");
    words.push(Scrap { text: "9.99".into(), area: Area { x: words[1].area.right() + 12., y: 20., w: 23., h: 10.5 } });
    let one = Look { plain: true, lines: vec![words] };
    assert_eq!(merge(&[one.clone(), one]).han[0].text, "Total ???.??");
}

#[test]
fn a_sign_seen_once_is_enough() {
    assert_eq!(read(&[(true, "9.99 per month"), (true, "9.99 per month"), (true, "$9.99 per month")]).0, "$9.99 per month");
    assert_eq!(read(&[(true, "4,99 / Monat"), (true, "4,99 / Monat"), (true, "4,99 € / Monat")]).0, "4,99 € / Monat");
    assert_eq!(read(&[(true, "49,99/ ay"), (true, "49,99/ ay"), (true, "₺49,99/ ay")]).0, "₺49,99/ ay");
}

#[test]
fn usual_misreads_are_put_right() {
    for (seen, meant) in [
        ("自动续些", "自动续费"),
        ("Renews Januaty 14, 2027", "Renews January 14, 2027"),
        ("Ilmited trlal", "limited trial"),
        ("Total $1O.99", "Total $10.99"),
        ("2027年1月6日纟 丁", "2027年1月6日续订"),
        ("月額 2,400田", "月額 2,400円"),
        ("lptal edildi", "İptal edildi"),
    ] {
        assert_eq!(read(&[(true, seen), (true, seen)]).0, meant);
    }
    // 本来就对的不动
    for right in ["January 14, 2027", "Netflix Standard", "Illustrator 2026", "IONOS", "vercel.com/dashboard", "138****1234"] { assert_eq!(read(&[(true, right), (true, right)]).0, right); }
}

#[test]
fn columns_stay_apart() {
    let mut row = line(20., 20., "Next payment");
    row.extend(line(400., 20., "$20.00"));
    let one = Look { plain: true, lines: vec![row] };
    let scan = merge(&[one.clone(), one.clone(), one]);
    assert_eq!(scan.han.iter().map(|s| &*s.text).collect::<Vec<_>>(), ["Next payment", "$20.00"]);
}

#[test]
fn empty_reads_are_fine() {
    assert!(merge(&[]).han.is_empty());
    assert!(merge(&[Look::default(), Look { plain: true, lines: vec![vec![], vec![Scrap { text: "0".into(), area: Area { x: 1., y: 1., w: 0., h: 0. } }]] }]).han.is_empty());
    assert_eq!(letter(&Look::default()), None);
    assert!((letter(&look(true, &["Total", "Hello"])).unwrap() - 14.).abs() < 0.1);
}
