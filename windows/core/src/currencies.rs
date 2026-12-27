use crate::language::Lang;
use crate::money::{COMMON, OTHERS};

/// 系统译名表里的叫法，和 Mac 版显示的一样。顺序同 COMMON 接 OTHERS
const NAMES: [&str; 5] = [
    "美元|欧元|英镑|日元|人民币|土耳其里拉|港元|新台币|加拿大元|澳大利亚元|韩元|新加坡元|印度卢比|泰铢|马来西亚林吉特|越南盾|菲律宾比索|印度尼西亚卢比|瑞士法郎|瑞典克朗|挪威克朗|丹麦克朗|波兰兹罗提|捷克克朗|匈牙利福林|罗马尼亚列伊|乌克兰格里夫纳|以色列新谢克尔|阿联酋迪拉姆|沙特里亚尔|巴西雷亚尔|墨西哥比索|阿根廷比索|智利比索|哥伦比亚比索|南非兰特|新西兰元|尼日利亚奈拉|埃及镑|俄罗斯卢布",
    "美元|歐元|英鎊|日圓|人民幣|土耳其里拉|港幣|新台幣|加幣|澳幣|韓元|新加坡幣|印度盧比|泰銖|馬來西亞令吉|越南盾|菲律賓披索|印尼盾|瑞士法郎|瑞典克朗|挪威克朗|丹麥克朗|波蘭茲羅提|捷克克朗|匈牙利福林|羅馬尼亞列伊|烏克蘭格里夫納|以色列新謝克爾|阿拉伯聯合大公國迪爾汗|沙烏地里亞爾|巴西雷亞爾|墨西哥披索|阿根廷披索|智利披索|哥倫比亞披索|南非蘭特|紐西蘭幣|奈及利亞奈拉|埃及鎊|俄羅斯盧布",
    "US Dollar|Euro|British Pound|Japanese Yen|Chinese Yuan|Turkish Lira|Hong Kong Dollar|New Taiwan Dollar|Canadian Dollar|Australian Dollar|South Korean Won|Singapore Dollar|Indian Rupee|Thai Baht|Malaysian Ringgit|Vietnamese Dong|Philippine Peso|Indonesian Rupiah|Swiss Franc|Swedish Krona|Norwegian Krone|Danish Krone|Polish Zloty|Czech Koruna|Hungarian Forint|Romanian Leu|Ukrainian Hryvnia|Israeli New Shekel|United Arab Emirates Dirham|Saudi Riyal|Brazilian Real|Mexican Peso|Argentine Peso|Chilean Peso|Colombian Peso|South African Rand|New Zealand Dollar|Nigerian Naira|Egyptian Pound|Russian Ruble",
    "US Dollar|Euro|British Pound|Japanese Yen|Chinese Yuan|Turkish Lira|Hong Kong Dollar|New Taiwan Dollar|Canadian Dollar|Australian Dollar|South Korean Won|Singapore Dollar|Indian Rupee|Thai Baht|Malaysian Ringgit|Vietnamese Dong|Philippine Peso|Indonesian Rupiah|Swiss Franc|Swedish Krona|Norwegian Krone|Danish Krone|Polish Zloty|Czech Koruna|Hungarian Forint|Romanian Leu|Ukrainian Hryvnia|Israeli New Shekel|United Arab Emirates Dirham|Saudi Riyal|Brazilian Real|Mexican Peso|Argentine Peso|Chilean Peso|Colombian Peso|South African Rand|New Zealand Dollar|Nigerian Naira|Egyptian Pound|Russian Rouble",
    "米ドル|ユーロ|英国ポンド|日本円|中国人民元|トルコ リラ|香港ドル|新台湾ドル|カナダ ドル|オーストラリア ドル|韓国ウォン|シンガポール ドル|インド ルピー|タイ バーツ|マレーシア リンギット|ベトナム ドン|フィリピン ペソ|インドネシア ルピア|スイス フラン|スウェーデン クローナ|ノルウェー クローネ|デンマーク クローネ|ポーランド ズウォティ|チェコ コルナ|ハンガリー フォリント|ルーマニア レイ|ウクライナ フリヴニャ|イスラエル新シェケル|アラブ首長国連邦ディルハム|サウジ リヤル|ブラジル レアル|メキシコ ペソ|アルゼンチン ペソ|チリ ペソ|コロンビア ペソ|南アフリカ ランド|ニュージーランド ドル|ナイジェリア ナイラ|エジプト ポンド|ロシア ルーブル",
];

/// 货币叫什么。表里没有的写代码
pub fn name(code: &str) -> &str {
    let i = COMMON.iter().chain(OTHERS).position(|c| *c == code);
    i.and_then(|i| NAMES[Lang::now() as usize].split('|').nth(i)).unwrap_or(code)
}

#[test]
fn every_currency_has_a_name() {
    for all in NAMES { assert_eq!(all.split('|').count(), COMMON.len() + OTHERS.len()); }
    assert_eq!((name("USD"), name("RUB"), name("XYZ")), ("美元", "俄罗斯卢布", "XYZ"));
}
