//! 填哪个：只有一个明显胜出的才填，几个都像的列出来，都不像就空着
use std::sync::LazyLock;

use super::page::{CLOCK, Cell, Page, Sum, cjk};
use super::scan::Area;
use super::{Bill, Moment, Offer, Price, Word, Word::*, count, least, meet, most, patterns, unique};
use crate::brands;
use crate::card::{self, Card};
use crate::day::Day;
use crate::icu::{Pattern, numeric, plain, simplified, traditional};
use crate::money::Amount;
use crate::subscription::{Cycle, Unit};

/// 浏览器自己的标签页、书签，上面写着别的网站，不能拿来认名字。floor 是它们的下沿，网页从这里开始
struct Frame {
    hidden: Vec<usize>,
    floor: f64,
}

patterns! {
    METERED = "varies|usage-based|based on (?:your )?usage|pay[- ]as[- ]you[- ]go|(?<![a-z])metered|按量|后付费|从量|以实际.{0,6}为准";
    ACCOUNT = "(?<![a-z])(?:sepa|iban|account|girokonto|konto|compte|cuenta|hesap|phone|mobile|tel|id|customer|member|order|invoice|telefon|telephone|telefono)(?![a-z])|账号|账户|帐号|帐户|用户|客户|会员|编号|单号|手机|电话|微信支付|支付宝|(?<![a-z])(?:wechat|alipay|paypal)|口座|アカウント|電話|番号";
    /// 页面上明明白白写着“按年付”
    SETTLED = "(?<![a-z])(?:billed|paid|charged|invoiced) (?:annually|yearly|quarterly|monthly|every|once)|按[年季月]付|jahrlich (?:abgerechnet|bezahlt)|facture annuellement";
    /// 只有日文里才这样写的字和词
    NIPPON = "[価円込払済総変発売読応関覧検様継権]|次回|請求(?:日|額|書)|決済|月額|年額|契約|予定日";
    /// 加拿大、澳大利亚、新西兰、新加坡、香港的账单也写 $
    DOLLARS = r"(?<![a-z])(?:gst|hst|qst|abn|acn|canad[a-z]+|australi[a-z]+|new zealand|singapore|hong kong|toronto|vancouver|montreal|sydney|melbourne|auckland)(?![a-z])|\.(?:com\.au|ca|com\.sg|com\.hk|co\.nz)(?:/|$|\s)";
    CADENCE = "cycle|frequency|interval|billing|payment|schedule|term|周期|频率|サイクル|間隔|支払|付款|缴费|计费|donem|dongu|periodi|frecuencia|intervall|zahl";
    TURNED = "(?:has been|was|is|been|successfully|subscription|membership|plan|you(?:'ve| have)?) cancell?ed|cancell?ed (?:on|your)|(?:will not|won'?t|does not|doesn'?t|not) (?:be |automatically |auto-?)*renew|cancels on|set to cancel|(?:turned|switched) off (?:your )?(?:auto|automatic|recurring)|(?:no|not any|aren't any) (?:more|further|upcoming|future|scheduled) (?:payments?|charges?|renewals?|bills?)|(?:won't|will not) be (?:charged|billed) again|auto[- ]?renew(?:al|s)?(?: is| has been| status)?:? ?(?:turned |currently )?(?:off|disabled|inactive|no)(?![a-z])|iptal edildi|otomatik yenileme:? (?:kapali|devre disi)|yenilenmeyecek|gekundigt|nicht (?:automatisch )?verlangert|resiliee?(?![a-z])|ne sera pas renouvele|ha sido cancelad[oa]|suscripcion cancelada|no se renovara|(?:自动|自動)(?:续费|续订|扣款|扣费|续期|更新)(?:状态|服务|功能)?[:]? ?(?:已|未)?(?:关闭|开启失败|开通失败|取消|停止|终止|停用|オフ|無効|无效)|(?:自动|自動)(?:续费|续订|扣款|扣费|续期|更新)(?:状态|服务|功能)?[:]? ?(?:未开启|未开通|未启用|未设置|关)|已(?:取消|关闭|停止|终止)(?:自动)?(?:续费|续订|订阅|会员)|不(?:会)?再?(?:自动)?(?:续费|续订|扣款|扣费)|已退订|解约(?:手続き?)?(?:が|を)?(?:済|しました|され|完了|受け付け)|(?:更新|请求)(?:は|も)?(?:されません|ありません|行われません)";
    STATE = "(?:has been|was|is|successfully|subscription|membership|plan|you(?:'ve| have)?) cancell?ed|cancell?ed on|(?:turned|switched) off|(?:off|disabled|inactive|已?关闭|已?取消|已停止|未开启|kapali|オフ)$";
    SUPPOSING = "(?<![a-z])(?:if|when|once|unless|gift|before you)(?![a-z])|如果|如需|若|取消后|关闭后|到期后|赠送|场合|设为|设置为|改为|转为";
    COUNTER = r"[(] ?\d+ ?[)]$";
    PAID_BY = "payment method|pay with|paid with|card|付款方式|支付方式|扣款方式|缴费方式|支払い?方法|odeme yontemi|zahlungsart|zahlungsmethode|moyen de paiement|metodo de pago";
    ADDRESS = r"https?:/|^.{0,3}?[a-z0-9-]+(?:\.[a-z0-9-]+)*\.[a-z]{2,}(?:/|$)";
    LINK = r"https?:|\.(?:com|net|org|io|dev|app|ai|cn|jp|tw|de|uk)/";
    BARE = r"^.{0,3}?[a-z0-9-]+(?:\.[a-z0-9-]+)+/[a-z0-9]";
    /// 网址，不是产品型号
    SITE = r"\.(?:com|net|org|io|dev|app|ai|cn|co|me|xyz|cloud|example|local|jp|uk|de|tr|tw|hk)(?:/|$)";
    DULL = "^(?:my |your |the |all |manage |current |active )*(?:plans?|packages?|subscriptions?|billing|account|settings|products?|services?|details?|invoices?|payments?|overview|dashboard|membership|orders?|licenses?|usage|general|welcome|home|support|status|active|pricing|history|information|method|summary|cycle|date|due|members?|profile|security|help|name|email|on|off|enabled|disabled|yes|no|paid|unpaid|credit card|and|&|/| )+$|^(?:我的|当前|全部|管理)?(?:已?开启|已?关闭|正常|运行中|生效中|使用中|有效|成功|计划|方案|订阅|订单|账单|帐单|账户|帐户|账号|设置|产品|服务|详情|会员|套餐|续费|自动续费|付款|支付|信息|管理|概览|控制台|首页|中心|个人中心|记录|历史|/| )+$|^(?:アカウント|プラン|お支払い|请求|契约|サブスクリプション|设定|会员|信息|情报|管理| )+$";
    MODEL = r"^(?=[^ ]*[a-z])(?=[^ ]*[\d.-])[a-z0-9][a-z0-9._-]{5,}$";
    ORDER = r"^[a-z]{1,4}-?\d{3,}|\d{4}-\d{4}";
    NAMING = String::from("^(?:product|service|subscription|package|item) name:?$|^(?:urun|hizmet) adi:?$|")
        + &plain("^(?:商品|产品|服务|业务|项目|订阅|自动续费)(?:名称?|项目|内容):?$|^(?:サービス|商品)名$");
    /// 旁边写的是套餐：别处认不出名字时才用
    PLAN = String::from("^(?:product|service|plan|subscription|package|item)(?: name)?:?$|^(?:urun|hizmet|paket|produkt|tarif|bezeichnung|produit|offre|formule|forfait|producto|servicio|prodotto|produto):?$|")
        + &plain("^(?:套餐|会员)(?:名称?|类型)?:?$|^(?:ご)?(?:契约|利用)?(?:中の)?プラン(?:名)?$");
    /// 光写着“专业版”“Premium”，看不出是什么
    TIER = "^(?:pro|plus|premium|basic|standard|starter|team|business|family|individual|personal|enterprise|max|ultra|gold|silver)(?: plan)?$|^.{1,3}(?:版|会员|套餐|プラン)$";
    /// 收据邮件的标题：“Your receipt for Bear Pro”
    MAIL = r"(?:[Rr]eceipt|[Ii]nvoice|[Oo]rder|[Ss]ubscription|[Tt]rial|[Ww]elcome|[Mm]embership) (?:for|to|of|from) ((?:[A-Z][\p{L}\d+.']*)(?: [A-Z][\p{L}\d+.']*){0,2})";
    /// 中文邮件和短信开头的【喜马拉雅】
    SENDER = "【(?![^】]*(?:提醒|通知|提示|重要|公告|账单|帳單|优惠|活动|订单|验证))([^】]{2,16})】";
    /// 按钮、链接、邮箱里的工具栏、表格里的标签，都不是名字
    CHORE = r"[›»→>]$|(?:期限|方式|时间|日期|状态|编号|名称|渠道|周期|金额|号码|类型|说明|明细|详情|规格|配置|地域|系统|内存|带宽)$|(?<![a-z])(?:date|method|status|type|number|id|period|term|frequency|address|details)$|回复|转发|删除|标记为|收件|发件|写信|草稿|垃圾邮件|(?<![a-z])(?:reply|forward|inbox|compose|drafts|spam|unsubscribe|archive|snooze)(?![a-z])";
    /// 卡的名字，后面跟着四位数，中间只隔着星号、“ending in”这类。“card”“discover”是平常的词，得真有星号或“尾号”；连名字都没有的也是。
    /// 重复的部分都用 +（吃进去就不吐出来），不然一长串星号能算上几分钟
    TAILED = {
        let mask = "[•·・∙●○*…⋯.]";
        let four = r"(?<![\d,/]|\d[.-])(\d{4})(?![\d年月元円]|[/.,-]\d| ?\d{0,2}[•*]{2}|(?:[ -]\d{4}){2}|[ -]\d{6}[ -]\d{5})";
        let sure = r"(?:(?<![a-z])(?:visa|master ?card|union ?pay|american express|amex|jcb|(?:credit|debit) card)(?![a-z])|万事达卡?|银联卡?|运通卡?|信用卡|借记卡|储蓄卡|银行卡|银行(?=[(]\d{4}[)])|(?:クレジット|デビット)カード)";
        let word = "(?:银行|(?<![a-z])(?:discover|(?:bank )?card|kreditkarte|karte|karti?|carte|tarjeta)(?![a-z])|カード)";
        let tail = format!("(?:{mask}|x(?=x)|(?<=x)x|{}", "尾号|末尾|末四[位码]|后四位|下 ?4 ?桁|卡号|番号|(?<![a-z])(?:ending|ends|endet|endend|terminant|terminad[ao]|biten|no|number)(?![a-z]))");
        let link = r"(?:[\s:;,。、#()\[\]-]|(?<![a-z])(?:in|with|auf|mit|se|par|en|ile)(?![a-z]))";
        let level = "(?<![a-z])(?:credit|debit|prepaid|virtual|classic|gold|platinum|signature|infinite|business|corporate|world|elite|electron)(?![a-z])";
        // 整个卡号都写着的，跳过前面几位。不是四组四位的（美国运通、十九位的银联）不认
        let glue = format!("(?:{sure}|{word}|{level}|{tail}|{link}|{}", r"(?:\d{4}[ -]){3}(?=\d{4}(?![ -]\d{3}(?!\d)))|\d{4} ?\d{0,2}(?= ?[•*]{2}))");
        format!(r"(?:((?:{sure}|{word}(?=(?:{link}|{word}|{sure}){{0,9}}+{tail})){glue}{{0,60}}+)|(?<![\p{{L}}\p{{N}}_•·・∙●○*…⋯.]){mask}{{3,60}}+ ?|(?:尾号|末尾|末四[位码]|后四位|(?<![a-z])ending(?: in| with)?(?![a-z]))[\s:(]{{0,9}}+){four}")
    };
}
const PAYERS: [&str; 6] = ["alipay", "paypal", "stripe", "visa", "mastercard", "wechat"];
/// 自己也是商店、收款方的：页面上还有别的服务时，订的是那个
const HOSTS: [&str; 3] = ["apple", "google", "microsoft"];

/// 大约多少天，只用来比长短
fn length(c: Cycle) -> i64 {
    c.count
        * match c.unit {
            Unit::Week => 7,
            Unit::Month => 30,
            Unit::Year => 365,
        }
}
/// 去掉前面的图标和圆点
fn bare(s: &str) -> &str { s.trim_start_matches(|c: char| !c.is_alphabetic() && !numeric(c)).trim() }
/// 两边写法不一样的字有几个
fn changed(a: &str, b: &str) -> usize { a.chars().zip(b.chars()).filter(|(a, b)| a != b).count() }

impl Page {
    pub fn bills(&self) -> Vec<Bill> {
        let (zones, frame) = (self.split(), self.chrome());
        if zones.len() > 1 {
            let echo = self.echoes(&zones);
            let mut seen: Vec<(Bill, Option<(f64, f64)>)> = vec![];
            for zone in &zones {
                let b = self.decide(zone, true, &echo, &frame);
                if b.stopped || b.amount.is_none() && b.amounts.is_empty() { continue; }
                let shape = self.shape(zone);
                // 同一笔在页面上写了两遍的，算一个。名字不同、排得又一模一样的，是正好同一天扣同样钱的两个
                let twice = seen.iter().any(|(o, t)| {
                    o.amount == b.amount && o.currency == b.currency && o.day == b.day && o.days == b.days
                        && (o.name == b.name || shape.zip(*t).is_none_or(|(s, t)| (s.0 - t.0).abs() > self.line || (s.1 - t.1).abs() > self.line * 0.5))
                });
                if !twice { seen.push((b, shape)); }
            }
            if seen.len() > 1 {
                let mut seen: Vec<Bill> = seen.into_iter().map(|s| s.0).collect();
                let all = 0..self.cells.len();
                // 付款方式常常只在页面上写一遍，每个订阅都算
                let shared = self.plastics(&all.clone().filter(|i| !zones.iter().any(|z| z.contains(i))).collect::<Vec<_>>());
                for b in &mut seen { if b.cards.is_empty() { b.cards.clone_from(&shared); } }
                if seen.iter().all(|b| b.brand.is_none()) && let Some(page) = self.brand(&all.filter(|i| !frame.hidden.contains(i)).collect::<Vec<_>>(), None, true) {
                    for b in &mut seen {
                        b.brand = Some(page.key);
                        if b.name.is_empty() { b.name = page.title.into(); }
                    }
                }
                return seen;
            }
        }
        let one = self.decide(&(0..self.cells.len()).collect::<Vec<_>>(), false, &[], &frame);
        if one.is_empty() && one.brand.is_none() { vec![] } else { vec![one] }
    }

    /// 这一块里金额和日期隔着多远，用来看几块排得是不是一样
    fn shape(&self, zone: &[usize]) -> Option<(f64, f64)> {
        let d = self.cells[self.dated(zone)?].area;
        let p = zone.iter().map(|i| &self.cells[*i]).find(|c| c.prices.iter().any(|p| p.weight >= 6))?.area;
        Some((p.x - d.x, p.mid() - d.mid()))
    }
    /// 第一个写着将来扣款日的
    fn dated(&self, zone: &[usize]) -> Option<usize> { zone.iter().copied().find(|i| self.cells[*i].days.iter().any(|d| d.role.is_some_and(Word::good) && d.coming(self.today))) }

    fn decide(&self, inside: &[usize], many: bool, echo: &[(usize, f64)], frame: &Frame) -> Bill {
        let (cells, today) = (&self.cells, self.today);
        let mut bill = Bill::default();
        let prices: Vec<&Sum<Price>> = inside.iter().flat_map(|i| &cells[*i].prices).collect();
        let days: Vec<&Sum<Moment>> = inside.iter().flat_map(|i| &cells[*i].days).collect();
        // “赠送的订阅不会自动续费”这类话，抵不过明明白白写着的下次扣款
        let going = days.iter().any(|d| d.role == Some(Next) && d.coming(today)) || prices.iter().any(|p| p.weight == 12);
        bill.stopped = inside.iter().any(|i| self.stops(*i, going));

        // 日期：下次扣款最可信；其次试用到期；再次是应付、到期、出账，三个写得不一样就让人选
        let dates = |roles: &[Word]| -> Vec<&Sum<Moment>> { days.iter().copied().filter(|d| d.role.is_some_and(|r| roles.contains(&r)) && d.coming(today)).collect() };
        let found = [&[Next][..], &[Renew], &[Trial], &[Due, Expiry, Statement]].into_iter().map(dates).find(|d| !d.is_empty()).unwrap_or_default();
        let later = |list: &[&Sum<Moment>]| unique(list.iter().flat_map(|d| d.value.days.iter().copied().filter(|x| *x >= today)));
        let mut options = later(&found);
        // 有好几个日子都说是下次扣款，和金额写在一起的那个才是
        if options.len() > 1 {
            let paid: Vec<_> = found.iter().copied().filter(|d| std::iter::once(d.cell).chain(self.row(d.cell)).any(|c| cells[c].prices.iter().any(|p| p.weight == 12))).collect();
            let paid = later(&paid);
            if paid.len() == 1 { options = paid; }
        }
        // 只有到期日、没写扣款日，页面上又有别的将来的日子：说不准是哪天
        if !found.is_empty() && found.iter().all(|d| matches!(d.role, Some(Due | Expiry | Statement))) {
            let others = days.iter().filter(|d| d.role.is_none() && !d.value.yearless && d.value.days.len() == 1 && d.value.days[0] >= today).map(|d| d.value.days[0]);
            options = unique(options.into_iter().chain(others));
        }
        if !bill.stopped {
            if options.len() == 1 && found.iter().any(|d| d.value.sure && d.value.days == options) {
                bill.day = Some(options[0]);
                bill.month_day = found.iter().filter(|d| d.value.days == options).filter_map(|d| d.value.month_day).find(|d| *d != options[0].parts().day);
            } else if !options.is_empty() {
                options.truncate(3);
                bill.days = options;
            } else {
                // 没写明是什么日子的，只当作提示
                let loose = days.iter().filter(|d| d.role.is_none() && !d.value.yearless && d.value.sure).map(|d| d.value.days.iter().copied().filter(|x| *x > today).collect::<Vec<_>>());
                let mut loose = unique(loose.filter(|d| !d.is_empty()));
                if loose.len() == 1 { bill.days = loose.remove(0); }
            }
        }
        // 试用到 22 号、23 号扣第一笔，也算试用
        bill.trial = bill.day.is_some_and(|day| days.iter().any(|t| t.trial && t.value.days.iter().any(|d| (0..=1).contains(&(day - *d)))));

        // 周期：说明了多久付一次的最可信，金额后面跟着的其次，套餐名字里的再次，最后看以前的扣款间隔
        // “每周限额”“每月用量重置”说的不是付款
        let idle = |c: &Cell| c.prices.is_empty() && c.reads[0].words.iter().any(|w| w.word == Aside) && !c.reads[0].rhythms.iter().any(|r| r.billing);
        let beats: Vec<(Cycle, bool)> = inside.iter().filter(|i| !cells[**i].pitch && !idle(&cells[**i])).flat_map(|i| cells[*i].beats.iter().map(|b| (b.cycle, b.billing || self.asked(*i)))).collect();
        let billing = unique(beats.iter().filter(|b| b.1).map(|b| b.0));
        let past = self.history(inside);

        // 金额
        let live: Vec<&Sum<Price>> = prices.iter().copied().filter(|p| p.weight >= 6).collect();
        let top = live.iter().map(|p| p.weight).max().unwrap_or(0);
        // “每月 8 美元，按年付”：写的是折算价，不是真正要扣的
        let folded = |p: &Sum<Price>| {
            if let Some(c) = p.value.cycle { return billing.len() == 1 && length(billing[0]) > length(c); }
            // 没写周期，但是按年付，而且差不多就是那个年价的十二分之一。得是同一种钱：看不出是哪国的，就比符号
            let alike = |a: &Price, b: &Price| {
                let c = self.offer(a).currency;
                c == self.offer(b).currency && (c.is_some() || a.mark == b.mark)
            };
            billing == [Cycle::YEARLY] && live.iter().any(|q| q.value.cycle == Some(Cycle::YEARLY) && alike(&p.value, &q.value) && near(q.value.amount, p.value.amount.scaled(12, 1), q.value.amount))
        };
        // 写明了续订价的，旁边那些没写明的就不看了
        let bar = if top >= 10 || live.iter().any(|p| p.role == Some(Renew) && p.weight == top && !folded(p)) { top } else { top - 2 };
        let real: Vec<&Sum<Price>> = live.iter().copied().filter(|p| !folded(p) && p.weight >= bar).collect();
        let mut offers = unique(real.iter().map(|p| self.offer(&p.value)));
        if offers.len() > 1 && let Some(one) = self.stand_out(&real).or_else(|| total(&real, &prices)).or_else(|| self.nearest(&real, &found, bill.day)) && !one.rough { offers = vec![self.offer(&one.value)]; }
        // 最像的那个是估出来的，旁边明细里的小数目就更不用列了
        let best: Vec<_> = real.iter().filter(|p| p.weight == top).collect();
        let guess = !best.is_empty() && best.iter().all(|p| p.rough);
        if offers.len() > 3 || guess && !real.iter().any(|p| p.weight < top && p.value.cycle.is_some()) { offers = unique(best.iter().map(|p| self.offer(&p.value))); }
        let mut chosen: Option<&Sum<Price>> = None;
        if offers.len() == 1 && let Some(c) = real.iter().copied().find(|p| p.value.sure && self.offer(&p.value) == offers[0]) {
            chosen = Some(c);
            // 按用量算的，每期都不一样；估出来的，也还不是最后的数。都只当作参考
            if c.rough || inside.iter().any(|i| cells[*i].says(&METERED)) { chosen = None; }
            // 写着“+ 税”，下面又有含税的合计，不知道会扣哪个
            if real.iter().any(|p| p.value.plus_tax) && let Some(sum) = prices.iter().find(|p| p.role == Some(Total) && p.value.amount > offers[0].amount && p.value.amount < offers[0].amount.scaled(2, 1)) {
                offers.push(self.offer(&sum.value));
                chosen = None;
            }
            // 有个大字写着的价格，选中的却是一句话里顺口提到的：不知道哪个才是，让人点
            let big = |p: &&&Sum<Price>| {
                let c = &cells[p.cell];
                p.role.is_none() && p.weight >= 3 && c.prices.len() == 1 && c.size() < 24 && c.area.h > self.line * 1.6 && !folded(p)
            };
            if let Some(c) = chosen && c.weight < 9 && cells[c.cell].size() >= 24 && let Some(big) = prices.iter().filter(|p| p.value.amount != c.value.amount).find(big) {
                offers = vec![self.offer(&big.value), self.offer(&c.value)];
                chosen = None;
            }
        } else if live.is_empty() {
            // 页面上只有付款记录：最近两次一样，就当作下次也一样
            let plain = unique(prices.iter().filter(|p| p.weight == 3 && p.value.sure).map(|p| self.offer(&p.value)));
            if let Some(same) = past.amount {
                offers = vec![same];
                chosen = prices.iter().copied().find(|p| self.offer(&p.value) == same);
            } else if plain.len() == 1 && (past.offers.is_empty() || past.offers.contains(&plain[0])) {
                offers = plain;
            } else {
                offers = if past.offers.len() <= 3 { past.offers } else { vec![] };
            }
        }
        if let Some(c) = chosen {
            (bill.amount, bill.currency) = (Some(c.value.amount), self.offer(&c.value).currency);
        } else if (2..=3).contains(&offers.len()) || offers.len() == 1 && !live.iter().any(|p| folded(p)) {
            if offers.iter().all(|o| o.currency == offers[0].currency) { bill.currency = offers[0].currency; }
            bill.amounts = offers;
        }

        // 和选中的金额写在同半句话里的付款周期
        let mut own = vec![];
        if let Some(c) = chosen {
            own = unique(c.spots.iter().flat_map(|(r, at)| {
                let r = &cells[c.cell].reads[*r];
                let part = r.clause(at);
                r.rhythms.iter().filter(move |b| b.billing && meet(&b.range, &part)).map(|b| b.cycle)
            }));
            // 页面上还有个月价，正好是它的十二分之一：付的是整年
            if own.is_empty() && c.value.cycle.is_none() && prices.iter().any(|p| p.value.cycle == Some(Cycle::MONTHLY) && !cells[p.cell].pitch && near(p.value.amount.scaled(12, 1), c.value.amount, c.value.amount)) { own = vec![Cycle::YEARLY]; }
        }
        // 选中的金额后面没跟着周期，看别处同一个金额后面有没有
        let equal: Vec<&Sum<Price>> = match chosen {
            Some(c) if c.value.cycle.is_some() => vec![c],
            Some(c) => prices.iter().copied().filter(|p| p.value.amount == c.value.amount && !cells[p.cell].pitch).collect(),
            None => real,
        };
        let attached = unique(equal.iter().filter_map(|p| p.value.cycle));
        let named = unique(beats.iter().map(|b| b.0));
        // 两种付法都写着的（按月、按年各一个按钮），看选中的金额后面跟的是哪个
        let written = if billing.len() > 1 && attached.len() == 1 && !self.yearly(inside, attached[0]) { attached.clone() } else { billing.clone() };
        let ranked = [own, chosen.and_then(|c| c.value.cycle).into_iter().collect(), written, attached, named, past.cycle.into_iter().collect()];
        bill.cycle = ranked.iter().find(|l| !l.is_empty()).filter(|l| l.len() == 1).map(|l| l[0]);

        // 让人选的几个金额，周期可能不一样：一个写着“每月”，一个写着“每年”。选了哪个，就用它自己写着的，没写的空着。
        // 差不到一倍的不用分：一个含税一个不含税，多久扣一次是一样的
        if bill.amounts.len() > 1 {
            let written: Vec<Option<Cycle>> = bill
                .amounts
                .iter()
                .map(|o| {
                    let all = unique(prices.iter().filter(|p| p.weight > 2 && self.offer(&p.value) == *o).filter_map(|p| p.value.cycle));
                    if all.len() == 1 { Some(all[0]) } else { None }
                })
                .collect();
            let sums = || bill.amounts.iter().map(|o| o.amount);
            if unique(written.iter().flatten()).len() > 1 || sums().max() >= sums().min().map(|a| a.scaled(2, 1)) {
                bill.cycle = None;
                for (o, c) in bill.amounts.iter_mut().zip(written) { o.cycle = c; }
            }
        }
        if bill.amount.is_none() && bill.amounts.is_empty() && bill.day.is_none() && bill.days.is_empty() { bill.cycle = None; }
        bill.cards = self.plastics(inside);
        let near = chosen.map(|p| p.cell).or_else(|| found.first().map(|d| d.cell)).or_else(|| live.iter().find(|p| !folded(p) && p.weight >= bar).map(|p| p.cell));
        self.name(&mut bill, inside, near, many, echo, frame);
        bill
    }

    /// 这几格里写着的银行卡。手机号、银行账户、微信支付的尾号都不算
    fn plastics(&self, zone: &[usize]) -> Vec<Card> {
        let mut list: Vec<Card> = vec![];
        for i in zone.iter().copied().filter(|i| !self.cells[*i].pitch) {
            let (cell, text) = (&self.cells[i], &self.cells[i].reads[0].text);
            // 只写着“VISA”“信用卡”的，在左边或上面。带数字的是另一张卡
            let label: Vec<&String> = [self.left(i), self.above(i)].into_iter().flatten().filter(|c| self.cells[*c].size() < 24).map(|c| &self.cells[c].reads[0].text).filter(|t| !t.contains(numeric)).collect();
            // 另一遍里也看得出是卡的，尾号要一样；看不出的，那一遍里有这个数就行
            let all = TAILED.all(text);
            let other: Vec<String> = TAILED.all(&cell.other).into_iter().map(|m| m.groups[2].clone()).collect();
            for m in &all {
                let (named, tail) = (&m.groups[1], &m.groups[2]);
                // 只有星号或“尾号”、没说是卡的，可能是银行账户、电话
                if named.is_empty() && std::iter::once(text).chain(label.iter().copied()).any(|t| ACCOUNT.hits(t)) { continue; }
                // 两遍认出来的数字不一样，不知道哪个对，不提
                if !if other.is_empty() { cell.numbers.as_ref().is_none_or(|n| n.contains(tail)) } else { other.contains(tail) } { continue; }
                let mut c = Card::new("", None, tail, "");
                for s in std::iter::once(named).chain((all.len() == 1).then_some(text)).chain(label.iter().copied()) {
                    if c.brand().is_empty() { c.set_brand(card::only(&card::MARKS, s).unwrap_or("")); }
                    c.kind = c.kind.or_else(|| card::only(&card::KINDS, s));
                }
                let same = |o: &&mut Card| o.last4() == c.last4() && (o.brand() == c.brand() || o.brand().is_empty() || c.brand().is_empty()) && (o.kind == c.kind || o.kind.is_none() || c.kind.is_none());
                if let Some(o) = list.iter_mut().find(same) {
                    if o.brand().is_empty() { o.set_brand(c.brand()); }
                    o.kind = o.kind.or(c.kind);
                } else {
                    list.push(c);
                }
            }
        }
        list
    }

    /// 几个价格里有一个字号大得多，那是现在订的
    fn stand_out<'a>(&self, list: &[&'a Sum<Price>]) -> Option<&'a Sum<Price>> {
        let height = |p: &&Sum<Price>| self.cells[p.cell].area.h;
        let first = most(list.iter().copied(), height)?;
        let next = most(list.iter().copied().filter(|p| p.value.amount != first.value.amount), height)?;
        let cell = &self.cells[first.cell];
        (cell.prices.len() == 1 && cell.size() < 24 && cell.area.h > height(&next) * 1.45).then_some(first)
    }
    /// 紧挨着扣款日的那个，别的都离得远
    fn nearest<'a>(&self, list: &[&'a Sum<Price>], found: &[&Sum<Moment>], day: Option<Day>) -> Option<&'a Sum<Price>> {
        let day = day?;
        let spot = self.cells[found.iter().find(|d| d.value.days == [day] && d.ahead())?.cell].area;
        let far = |p: &&Sum<Price>| (self.cells[p.cell].area.mid() - spot.mid()).abs();
        let first = least(list.iter().copied(), far).filter(|p| far(p) < self.line * 8.)?;
        list.iter().all(|p| p.value.amount == first.value.amount || far(p) > (far(&first) * 2.4).max(self.line * 8.)).then_some(first)
    }
    /// 页面上明明白白写着“按年付”，和金额后面跟的不一样
    fn yearly(&self, inside: &[usize], cycle: Cycle) -> bool { inside.iter().map(|i| &self.cells[*i]).any(|c| !c.pitch && c.reads.iter().any(|r| SETTLED.hits(&r.text) && r.rhythms.iter().any(|b| b.billing && b.cycle != cycle))) }

    // 货币

    /// 只写了 $ 或 ¥ 的，看页面上别的字：有假名的是日元，有简体字的是人民币，英文页面的 $ 当美元
    fn offer(&self, p: &Price) -> Offer { Offer { amount: p.amount, currency: p.currency.or_else(|| self.twin(p)).or_else(|| self.marks.iter().find(|m| m.0 == p.mark).map(|m| m.1)), cycle: None } }
    /// 别处把同一个金额的货币写全了
    fn twin(&self, p: &Price) -> Option<&'static str> {
        let all = unique(self.cells.iter().flat_map(|c| &c.prices).filter(|q| q.value.amount == p.amount).filter_map(|q| q.value.currency));
        if all.len() == 1 { Some(all[0]) } else { None }
    }
    pub fn guess(&self) -> Vec<(&'static str, &'static str)> {
        let raw = self.cells.iter().map(|c| &*c.raw).collect::<Vec<_>>().join("\n");
        let kana = raw.chars().filter(|c| ('\u{3041}'..='\u{30FA}').contains(c)).count() > 3;
        let han = raw.chars().filter(|c| ('\u{4E00}'..='\u{9FFF}').contains(c)).count();
        let old = !kana && han > 0 && changed(&raw, &simplified(&raw)) > (han / 12).max(2);
        let named = unique(self.cells.iter().flat_map(|c| &c.prices).filter_map(|p| p.value.currency).filter(|c| ["USD", "CAD", "AUD", "HKD", "TWD", "NZD", "SGD", "MXN", "BRL"].contains(c)));
        // 日文账单可以一个假名都没有，简体字和日文汉字又有很多一样的，还会认错一两个字：比一比哪边的多，差不多就不猜
        let (new, japan) = (changed(&raw, &traditional(&raw)), NIPPON.all(&raw).len());
        let mut list = vec![];
        if kana || japan > new { list.push(("¥", "JPY")); } else if new > japan * 2 { list.push(("¥", "CNY")); }
        if !old { list.push(("元", "CNY")); }
        if named.len() == 1 { list.push(("$", named[0])); } else if !old && named.is_empty() && !DOLLARS.hits(&plain(&raw)) { list.push(("$", "USD")); }
        list
    }

    // 周期、记录、停了没有

    fn stops(&self, i: usize, firmly: bool) -> bool {
        let c = &self.cells[i];
        // “到期不续费（0）”是筛选用的标签页
        if c.says(&COUNTER) { return false; }
        if c.reads.iter().any(|r| TURNED.hits(&r.text) && (!firmly || STATE.hits(&r.text)) && !SUPPOSING.hits(&r.text)) { return true; }
        let Some(l) = self.left(i).or_else(|| self.over(i, 1.5)).map(|l| &self.cells[l]) else { return false };
        c.size() < 14 && l.size() < 30 && l.reads.iter().zip(&c.reads).any(|(a, b)| !TURNED.hits(&a.text) && TURNED.hits(&format!("{} {}", a.text, b.text)))
    }

    /// “付款周期　季付”：格子里只有一个周期，旁边的标签说的是怎么付
    fn asked(&self, i: usize) -> bool {
        let c = &self.cells[i];
        c.plain() && c.size() <= 24 && [self.left(i), self.over(i, 2.)].into_iter().flatten().any(|k| self.cells[k].size() <= 40 && self.cells[k].says(&CADENCE))
    }

    /// 以前的付款：最近两次的金额一样就用它；日子隔得很匀，就知道周期
    fn history(&self, inside: &[usize]) -> History {
        let mut list: Vec<(Day, Offer)> = vec![];
        for i in inside {
            for p in self.cells[*i].prices.iter().filter(|p| p.weight == 2 && p.value.sure) {
                let day = std::iter::once(*i).chain(self.row(*i)).flat_map(|k| &self.cells[k].days).find(|d| d.value.days.len() == 1 && d.value.days[0] <= self.today);
                if let Some(d) = day { list.push((d.value.days[0], self.offer(&p.value))); }
            }
        }
        list.sort_by_key(|l| std::cmp::Reverse(l.0));
        let next = inside.iter().flat_map(|i| &self.cells[*i].days).find(|d| d.role == Some(Next) && d.value.days.len() == 1).map(|d| d.value.days[0]);
        let days = unique(next.into_iter().chain(list.iter().map(|l| l.0)));
        let gaps: Vec<i64> = days.windows(2).map(|d| d[0] - d[1]).collect();
        let kinds = [(Cycle::WEEKLY, 7..=7), (Cycle::MONTHLY, 28..=31), (Cycle::QUARTERLY, 89..=92), (Cycle::HALF_YEARLY, 181..=184), (Cycle::YEARLY, 365..=366)];
        let cycle = kinds.into_iter().filter(|_| gaps.len() >= 2).find(|k| gaps.iter().take(4).all(|g| k.1.contains(g))).map(|k| k.0);
        History { amount: (list.len() >= 2 && list[0].1 == list[1].1).then(|| list[0].1), offers: unique(list.iter().take(3).map(|l| l.1)), cycle }
    }

    // 几个订阅

    /// 页面上并排列着几个订阅时，一个一块地分开。以每个将来的扣款日为中心，从中间最宽的空白处切
    fn split(&self) -> Vec<Vec<usize>> {
        let (cells, line) = (&self.cells, self.line);
        let mut anchors: Vec<usize> = (0..cells.len()).filter(|i| cells[*i].days.iter().any(|d| matches!(d.role, Some(Next | Renew | Due | Expiry | Trial)) && d.coming(self.today))).collect();
        anchors.sort_by(|a, b| cells[*a].area.y.total_cmp(&cells[*b].area.y).then(cells[*a].area.x.total_cmp(&cells[*b].area.x)));
        if anchors.len() < 2 { return vec![]; }
        // 并排列着的，每个写法都一样；到期日、续费日各写一个的，说的是同一个订阅
        let kinds: Vec<Option<Word>> = anchors.iter().map(|i| cells[*i].days.iter().find(|d| d.coming(self.today)).and_then(|d| d.role)).collect();
        if !kinds.iter().any(|k| kinds.iter().filter(|o| *o == k).count() > 1) { return vec![]; }
        let mut bands: Vec<Vec<usize>> = vec![];
        for a in anchors {
            match bands.last_mut() {
                Some(b) if cells[b[0]].area.row_overlap(cells[a].area) > 0.5 => b.push(a),
                _ => bands.push(vec![a]),
            }
        }
        // 表格里一行有到期日也有扣款日，钱只写着一个：是同一个订阅，留下更像扣款的那个。每块都有自己的价格才左右分
        for band in bands.iter_mut().filter(|b| b.len() > 1) {
            let top = band.iter().map(|i| cells[*i].area.y).fold(f64::MAX, f64::min);
            let end = band.iter().map(|i| cells[*i].area.bottom()).fold(f64::MIN, f64::max);
            let role = |i: &usize| cells[*i].days.iter().filter_map(|d| d.role).min();
            let paid = cells.iter().filter(|c| c.area.bottom() > top - line && c.area.y < end + line && c.prices.iter().any(|p| p.weight >= 6)).count();
            let best = band.iter().filter_map(role).min();
            if paid < 2 && band.iter().any(|i| role(i) != best) { band.retain(|i| role(i) == best); }
        }
        // 上下切
        let mut rows: Vec<Area> = cells.iter().map(|c| c.area).collect();
        rows.sort_by(|a, b| a.y.total_cmp(&b.y));
        let first = |k: usize| cells[bands[k][0]].area;
        let mids: Vec<f64> = (1..bands.len()).map(|k| widest(first(k - 1).bottom(), first(k).y, rows.iter().map(|b| (b.y, b.bottom())))).collect();
        let one = bands.len() == 1;
        let top = |k: usize| if k > 0 { mids[k - 1] } else if one { 0. } else { first(0).y - (first(1).y - mids[0]) };
        let end = |k: usize| if k < mids.len() { mids[k] } else if one { f64::INFINITY } else { first(k).bottom() + (mids[k - 1] - first(k - 1).bottom()) };
        let mut zones = vec![];
        for (k, band) in bands.iter().enumerate() {
            let inside: Vec<usize> = (0..cells.len()).filter(|i| cells[*i].area.mid() > top(k) && cells[*i].area.mid() < end(k)).collect();
            if band.len() == 1 {
                zones.push(inside);
                continue;
            }
            // 左右切
            let mut lefts: Vec<f64> = band.iter().map(|i| cells[*i].area.x).collect();
            lefts.sort_by(f64::total_cmp);
            let mut across: Vec<Area> = inside.iter().map(|i| cells[*i].area).collect();
            across.sort_by(|a, b| a.x.total_cmp(&b.x));
            let sides: Vec<f64> = lefts.windows(2).map(|s| widest(s[0], s[1], across.iter().map(|b| (b.x, b.right())))).collect();
            for n in 0..lefts.len() {
                zones.push(inside.iter().copied().filter(|i| {
                    let x = cells[*i].area.x + cells[*i].area.w / 2.;
                    (n == 0 || x > sides[n - 1]) && (n == sides.len() || x < sides[n])
                }).collect());
            }
        }
        zones
    }

    // 名字

    fn chrome(&self) -> Frame {
        let (cells, line) = (&self.cells, self.line);
        let limit = (self.height() * 0.16).max(line * 8.);
        let top: Vec<&Cell> = cells.iter().filter(|c| c.area.y < limit).collect();
        // 地址栏里是网址，上面只会有一排标签页。页面里也会写域名，那上面是网站的大标题
        let bar = top.iter().find(|c| {
            let b = c.area;
            let over: Vec<&Area> = top.iter().map(|o| &o.area).filter(|a| a.y < b.y - line * 0.5).collect();
            c.reads.iter().any(|r| (LINK.hits(&r.text) || BARE.hits(&r.text) || over.is_empty() && SITE.hits(&r.text)) && !r.text.contains('@')) && !over.iter().any(|a| a.h > b.h.max(line) * 1.4 || a.y < b.y - line * 4.)
        });
        let Some(b) = bar.map(|c| c.area) else { return Frame { hidden: vec![], floor: 0. } };
        let under: Vec<&Cell> = top.iter().copied().filter(|c| c.area.y > b.bottom() - b.h * 0.3 && c.area.y < b.bottom() + b.h * 2.4).collect();
        let next: Vec<&Cell> = least(under.iter().copied(), |c| c.area.y).map_or(vec![], |f| under.iter().copied().filter(|c| c.area.row_overlap(f.area) > 0.4).collect());
        let mut kinds = vec![];
        for c in &next {
            let mut rest = c.raw.clone();
            while kinds.len() < 9 && let Some((brand, range)) = brands::find(&rest) {
                if !kinds.contains(&brand.key) { kinds.push(brand.key); }
                rest.replace_range(range, "");
            }
        }
        // 书签那一行：写着好几家的名字，或者好几个小字排在一起
        let marks = kinds.len() > 1 || next.len() > 2 && next.iter().all(|c| c.area.h < b.h * 1.3);
        let shown = if marks { next } else { vec![] };
        let hides = |c: &Cell| c.area.y < limit && c.area.bottom() < b.y + b.h * 0.5 || shown.iter().any(|n| std::ptr::eq(*n, c));
        Frame { hidden: (0..cells.len()).filter(|i| hides(&cells[*i])).collect(), floor: if marks { shown.iter().map(|c| c.area.bottom()).fold(f64::MIN, f64::max) } else { b.bottom() } }
    }
    fn height(&self) -> f64 { self.cells.iter().map(|c| c.area.bottom()).fold(1., f64::max) }

    /// 字越大、离金额和日期越近，越可能是名字
    fn pull(&self, i: usize, spot: Option<Area>) -> f64 {
        let a = self.cells[i].area;
        (a.h / self.line).min(2.5) + spot.map_or(0., |s| 1.5 * (1. - ((s.mid() - a.mid()).abs() / self.height() * 2.).min(1.)))
    }

    fn brand(&self, list: &[usize], spot: Option<Area>, many: bool) -> Option<&'static brands::Brand> {
        let mut scores: Vec<(&'static brands::Brand, f64)> = vec![];
        let height = self.height();
        for i in list.iter().copied() {
            let c = &self.cells[i];
            let Some((b, _)) = brands::find(&c.raw).filter(|b| !PAYERS.contains(&b.0.key)) else { continue };
            if c.says(&PAID_BY) || self.left(i).is_some_and(|l| self.cells[l].says(&PAID_BY)) { continue; }
            let said = c.plain() && c.size() > if cjk(&c.raw) { 18 } else { 40 };
            // 页面顶上的多半是网站自己的名字；一句话里顺口提到的不太算数
            let score = self.pull(i, spot) * if said || c.pitch { 0.25 } else { 1. } + if c.says(&ADDRESS) { 2. } else { 0. } + if !many && c.area.y < height * 0.12 && !HOSTS.contains(&b.key) { 1. } else { 0. };
            match scores.iter_mut().find(|s| s.0 == b) {
                Some(s) => s.1 += score,
                None => scores.push((b, score)),
            }
        }
        if scores.iter().any(|s| !HOSTS.contains(&s.0.key) && s.1 > 1.) { scores.retain(|s| !HOSTS.contains(&s.0.key)); }
        let (top, best) = most(scores.iter().copied(), |s| s.1)?;
        // 页面顶上写 GitHub，订的是 GitHub Copilot：取更具体的那个
        let finer = scores.iter().find(|s| s.0 != top && s.0.title.strip_prefix(top.title).is_some_and(|r| r.starts_with(' ')) && s.1 > best * 0.4);
        Some(finer.map_or(top, |s| s.0))
    }

    /// 不是标签、不是数字、也不是“账单”“我的订阅”这类空话的一行
    fn title(&self, list: &[usize], spot: Option<Area>, many: bool, echo: &[(usize, f64)]) -> Option<String> {
        let list: Vec<usize> = list.iter().copied().filter(|i| self.telling(*i)).collect();
        // 上下两行小字，上面是名字，下面是编号、套餐
        let second = |i: usize| {
            let a = self.cells[i].area;
            list.iter().map(|k| self.cells[*k].area).any(|b| (b.x - a.x).abs() < self.line * 1.6 && b.y < a.y - self.line * 0.5 && b.y > a.y - self.line * 2.)
        };
        let rank = |i: &usize| {
            let a = self.cells[*i].area;
            let low = if spot.is_some_and(|s| a.y > s.bottom() + self.line) { 1.5 } else { 0. };
            let beside = if many { echo.iter().find(|e| e.0 == *i).map_or(0., |e| e.1) * 3. - a.x / 2000. - if second(*i) { 1. } else { 0. } } else { 0. };
            self.pull(*i, spot) - low + beside
        };
        most(list.iter().copied(), rank).map(|i| bare(&self.cells[i].raw).into())
    }
    /// 并排四五个一样大的短字，是标签页、菜单
    fn menu(&self, i: usize) -> bool {
        let all = self.row(i);
        all.len() > 2 && all.into_iter().all(|k| self.cells[k].plain() && self.brief(k) && (self.cells[k].area.h - self.cells[i].area.h).abs() < self.line * 0.35)
    }
    fn telling(&self, i: usize) -> bool {
        let c = &self.cells[i];
        let useful = c.plain() && !c.pitch && (2..=40).contains(&c.size()) && c.raw.contains(char::is_alphabetic) && !c.says(&CLOCK) && !c.says(&CHORE) && !self.menu(i);
        useful
            && !self.cells.iter().enumerate().any(|(k, o)| k != i && o.raw == c.raw)
            && !c.reads.iter().any(|r| DULL.hits(bare(&r.text)) || !r.words.is_empty() || !r.rhythms.is_empty() || TURNED.hits(&r.text) || PAID_BY.hits(&r.text) || ADDRESS.hits(&r.text) || r.text.contains('@'))
    }

    /// 并排的几块里，离日期一样远的地方都写着字，那才是名字；侧边栏的菜单对不齐
    fn echoes(&self, zones: &[Vec<usize>]) -> Vec<(usize, f64)> {
        let names: Vec<Vec<(usize, f64, f64)>> = zones
            .iter()
            .map(|z| {
                let Some(s) = self.dated(z).map(|i| self.cells[i].area) else { return vec![] };
                z.iter().copied().filter(|i| self.telling(*i)).map(|i| (i, self.cells[i].area.x - s.x, self.cells[i].area.mid() - s.mid())).collect()
            })
            .collect();
        let mut list = vec![];
        for (k, own) in names.iter().enumerate() {
            for n in own {
                let same = names.iter().enumerate().filter(|(o, all)| *o != k && all.iter().any(|m| (m.1 - n.1).abs() < self.line && (m.2 - n.2).abs() < self.line * 0.5)).count();
                list.push((n.0, same as f64 / (zones.len() - 1) as f64));
            }
        }
        list
    }

    fn name(&self, bill: &mut Bill, all: &[usize], near: Option<usize>, many: bool, echo: &[(usize, f64)], frame: &Frame) {
        let inside: Vec<usize> = all.iter().copied().filter(|i| !frame.hidden.contains(i)).collect();
        let spot = near.map(|i| self.cells[i].area);
        let own = self.brand(&inside, spot, many);
        bill.brand = own.map(|b| b.key);
        if many {
            bill.name = self.title(&inside, spot, true, echo).or_else(|| own.map(|b| b.title.into())).unwrap_or_default();
        } else if let Some(own) = own {
            bill.name = own.title.into();
            // 同一家买了几台服务器时，光写商家分不清，带上型号
            let model = |c: &&Cell| {
                let s = plain(&c.raw);
                c.area.h > self.line * 1.15 && MODEL.hits(&s) && !ORDER.hits(&s) && !SITE.hits(&s) && brands::find(&c.raw).is_none()
            };
            if let Some(c) = inside.iter().map(|i| &self.cells[*i]).find(model) { bill.name += &format!(" {}", c.raw); }
        } else if near.is_some() {
            let name = self.letter(&inside).or_else(|| self.written(&inside, &NAMING)).or_else(|| self.logo(&inside, frame.floor)).or_else(|| self.written(&inside, &PLAN)).or_else(|| self.title(&inside, spot, false, &[]));
            bill.name = name.unwrap_or_default();
        }
    }

    /// “商品名称”“サービス名”旁边写着的
    fn written(&self, list: &[usize], label: &Pattern) -> Option<String> {
        let fits = |i: &usize| {
            let c = &self.cells[*i];
            let s = plain(&c.raw);
            let s = bare(&s);
            c.plain() && !c.pitch && (2..=40).contains(&c.size()) && c.raw.contains(char::is_alphabetic)
                && ![&DULL, &ADDRESS, &MODEL, &CHORE, &TIER].iter().any(|p| p.hits(s))
                && [self.left(*i), self.over(*i, 1.2)].into_iter().flatten().any(|l| self.cells[l].reads.iter().any(|r| label.hits(bare(&r.text))))
        };
        list.iter().copied().find(fits).map(|i| bare(&self.cells[i].raw).into())
    }

    /// 不认识的服务：页面左上角的大字，多半是它的标志
    fn logo(&self, list: &[usize], floor: f64) -> Option<String> {
        let (cells, line) = (&self.cells, self.line);
        let list: Vec<usize> = list.iter().copied().filter(|i| cells[*i].area.y > floor - line * 0.3).collect();
        let low = |of: fn(Area) -> f64| list.iter().map(|i| of(cells[*i].area)).fold(f64::INFINITY, f64::min);
        // 大屏幕上网页常常居中，从内容的左边算起，不是从图的左边
        let (top, edge) = (low(|a| a.y), low(|a| a.x));
        let width = cells.iter().map(|c| c.area.right()).fold(f64::MIN, f64::max) - edge;
        let fits = |i: &usize| {
            let (c, a) = (&cells[*i], cells[*i].area);
            c.plain() && a.y < top + line * 5. && a.x - edge < width * 0.25 && a.h > line * 0.95 && (2..=20).contains(&c.size()) && c.raw.contains(char::is_alphabetic) && !(self.menu(*i) && self.left(*i).is_some())
                && !c.reads.iter().any(|r| DULL.hits(bare(&r.text)) || SITE.hits(&r.text) || CHORE.hits(&r.text) || !r.words.is_empty() || !r.rhythms.is_empty() || TURNED.hits(&r.text))
        };
        let best = least(list.iter().copied().filter(fits), |i| cells[*i].area.y + cells[*i].area.x * 0.1)?;
        let s = bare(&cells[best].raw);
        if count(s) < 2 { return None; }
        let mut rest = s.chars();
        Some(if s == s.to_lowercase() { rest.next()?.to_uppercase().chain(rest).collect() } else { s.into() })
    }
    fn letter(&self, list: &[usize]) -> Option<String> { list.iter().find_map(|i| MAIL.first(&self.cells[*i].raw).or_else(|| SENDER.first(&self.cells[*i].raw)).map(|m| m.groups[1].clone())) }
}

struct History {
    amount: Option<Offer>,
    offers: Vec<Offer>,
    cycle: Option<Cycle>,
}

/// 两个数差得不到 whole 的百分之一点五
fn near(a: Amount, b: Amount, whole: Amount) -> bool { (a + -b).max(b + -a).scaled(1000, 1) <= whole.scaled(15, 1) }

/// 一个正好是另外几项加起来的，它是合计
fn total<'a>(list: &[&'a Sum<Price>], all: &[&Sum<Price>]) -> Option<&'a Sum<Price>> {
    let top = *list.iter().rev().max_by_key(|p| p.value.amount)?;
    let sum = top.value.amount;
    let parts = unique(all.iter().filter(|p| p.value.amount < sum && p.value.amount.is_positive() && !p.value.minus && p.role != Some(Past)).map(|p| p.value.amount));
    let adds = || parts.iter().enumerate().any(|(i, a)| parts[i + 1..].iter().any(|b| *a + *b == sum));
    (parts.len() < 12 && list.iter().all(|p| p.value.amount == sum || parts.contains(&p.value.amount)) && adds()).then_some(top)
}

/// from 和 to 之间最宽的那道空白的正中。spans 从小到大排好
fn widest(from: f64, to: f64, spans: impl Iterator<Item = (f64, f64)>) -> f64 {
    let (mut edge, mut best) = (from, (-1., (from + to) / 2.));
    for (start, end) in spans.filter(|s| s.1 > from && s.0 < to + 1.) {
        if start - edge > best.0 && start > from { best = (start - edge, (start + edge) / 2.); }
        edge = edge.max(end);
    }
    best.1
}
