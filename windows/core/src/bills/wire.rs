//! 认账单在另一个进程里做，认出来的从这里装箱、拆箱。对面读过别人的图，交回来的每一格都要重新核对
use serde_json::{Map, Value, json};

use super::{Bill, Offer};
use crate::card::{Card, Kind};
use crate::day::Day;
use crate::money::{Amount, COMMON, OTHERS};
use crate::subscription::{Cycle, Unit};
use crate::brands;

/// 再多就不是一页账单了
const MOST: usize = 40;

pub fn pack(bills: &[Bill]) -> Vec<u8> {
    let offer = |o: &Offer| json!([o.amount.plain(), o.currency, o.cycle.map(cycle)]);
    let card = |c: &Card| json!([c.brand(), c.kind.map(Kind::key), c.last4()]);
    let one = |b: &Bill| {
        json!({
            "name": b.name, "brand": b.brand, "amount": b.amount.map(Amount::plain), "currency": b.currency, "cycle": b.cycle.map(cycle), "day": b.day.map(Day::iso), "monthDay": b.month_day, "trial": b.trial, "stopped": b.stopped,
            "amounts": b.amounts.iter().map(offer).collect::<Vec<_>>(), "days": b.days.iter().map(|d| d.iso()).collect::<Vec<_>>(), "cards": b.cards.iter().map(card).collect::<Vec<_>>(),
        })
    };
    serde_json::to_vec(&bills.iter().map(one).collect::<Vec<_>>()).unwrap()
}
fn cycle(c: Cycle) -> Value { json!([c.count, match c.unit { Unit::Week => "week", Unit::Month => "month", Unit::Year => "year" }]) }

/// 读不懂的返回空
pub fn unpack(data: &[u8]) -> Option<Vec<Bill>> { serde_json::from_slice::<Value>(data).ok()?.as_array()?.iter().take(MOST).map(|v| v.as_object().map(bill)).collect() }

fn bill(m: &Map<String, Value>) -> Bill {
    let word = |k: &str| m.get(k).and_then(Value::as_str);
    let list = |k: &str| m.get(k).and_then(Value::as_array).into_iter().flatten().take(MOST);
    let day = |v: &Value| Day::parse(v.as_str()?);
    Bill {
        // 数字太多的，可能把整个卡号认成了名字，不要
        name: word("name").filter(|n| n.chars().filter(|c| c.is_numeric()).count() < 12).unwrap_or_default().chars().filter(|c| !c.is_control()).take(80).collect(),
        brand: word("brand").and_then(brands::get).map(|b| b.key),
        amount: m.get("amount").and_then(amount),
        currency: word("currency").and_then(currency),
        cycle: m.get("cycle").and_then(read_cycle),
        day: m.get("day").and_then(day),
        month_day: m.get("monthDay").and_then(Value::as_i64).filter(|d| (1..=31).contains(d)),
        trial: m.get("trial") == Some(&Value::Bool(true)),
        stopped: m.get("stopped") == Some(&Value::Bool(true)),
        amounts: list("amounts").filter_map(|v| Some(Offer { amount: amount(v.get(0)?)?, currency: v.get(1).and_then(Value::as_str).and_then(currency), cycle: v.get(2).and_then(read_cycle) })).collect(),
        days: list("days").filter_map(day).collect(),
        cards: list("cards").filter_map(|v| Some(Card::new(v.get(0)?.as_str()?, v.get(1).and_then(Value::as_str).and_then(Kind::read), v.get(2)?.as_str()?, ""))).collect(),
    }
}
fn amount(v: &Value) -> Option<Amount> { Amount::read(v.as_str()?).filter(|a| a.is_positive()) }
fn currency(code: &str) -> Option<&'static str> { COMMON.iter().chain(OTHERS).find(|c| **c == code).copied() }
fn read_cycle(v: &Value) -> Option<Cycle> {
    let unit = match v.get(1)?.as_str()? { "week" => Unit::Week, "month" => Unit::Month, "year" => Unit::Year, _ => return None };
    Some(Cycle::new(v.get(0)?.as_i64()?.min(99), unit))
}

#[test]
fn what_goes_in_comes_out() {
    let full = Bill {
        name: "Netflix 高级".into(),
        brand: Some("netflix"),
        amount: Amount::read("139.99"),
        currency: Some("TRY"),
        cycle: Some(Cycle::new(3, Unit::Month)),
        day: Some(Day::new(2027, 1, 19)),
        month_day: Some(31),
        trial: true,
        stopped: false,
        amounts: vec![Offer { amount: Amount::from(9), currency: None, cycle: Some(Cycle::YEARLY) }],
        days: vec![Day::new(2027, 2, 3)],
        cards: vec![Card::new("visa", Some(Kind::Credit), "1234", "")],
    };
    let mut back = unpack(&pack(&[full.clone(), Bill::default()])).unwrap();
    assert_eq!(back.len(), 2);
    back[0].cards[0].id = full.cards[0].id;
    assert_eq!(format!("{:?}", back[0]), format!("{full:?}"));
    // 每种记得的货币都过得去
    for c in COMMON.iter().chain(OTHERS) { assert_eq!(currency(c), Some(*c), "{c}"); }
}

#[test]
fn nonsense_is_dropped() {
    assert!(unpack(b"").is_none() && unpack(b"{}").is_none() && unpack(b"[1]").is_none());
    let b = &unpack(br#"[{"name":"A\u0000\u001bB","brand":"no-such","amount":"-5","currency":"XXX","cycle":[0,"day"],"day":"2027-13-40","monthDay":99,"amounts":[["-1"],[]],"cards":[["visa"]]}]"#).unwrap()[0];
    assert_eq!((&*b.name, b.brand, b.amount, b.currency, b.cycle, b.day, b.month_day), ("AB", None, None, None, None, None, None));
    assert!(b.amounts.is_empty() && b.cards.is_empty());
    // 整个卡号不能当成名字存下来
    let name = |s: &str| unpack(&pack(&[Bill { name: s.into(), ..Bill::default() }])).unwrap().remove(0).name;
    assert_eq!((name("卡号 4242 4242 4242 4242"), name("Microsoft 365")), (String::new(), "Microsoft 365".into()));
}
