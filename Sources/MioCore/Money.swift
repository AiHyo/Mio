import Foundation

public enum Money {
    public static let plain = Locale(identifier: "en_US_POSIX")

    /// 直接列在下拉框里的货币
    public static let common = ["USD", "EUR", "GBP", "JPY", "CNY", "TRY", "HKD", "TWD", "CAD", "AUD"]
    public static let others = ["KRW", "SGD", "INR", "THB", "MYR", "VND", "PHP", "IDR", "CHF", "SEK", "NOK", "DKK", "PLN", "CZK", "HUF", "RON", "UAH", "ILS", "AED", "SAR", "BRL", "MXN", "ARS", "CLP", "COP", "ZAR", "NZD", "NGN", "EGP", "RUB"]

    private static let symbols = [
        "USD": "$", "EUR": "€", "GBP": "£", "JPY": "JP¥", "CNY": "¥", "TRY": "₺", "HKD": "HK$", "TWD": "NT$", "CAD": "CA$", "AUD": "A$",
        "KRW": "₩", "SGD": "S$", "INR": "₹", "THB": "฿", "VND": "₫", "PHP": "₱", "BRL": "R$", "MXN": "MX$", "NZD": "NZ$", "ILS": "₪", "UAH": "₴", "RUB": "₽", "NGN": "₦",
    ]

    /// 容易混淆的加前缀，没有通用符号的直接写代码
    public static func symbol(_ code: String) -> String { symbols[code] ?? code + " " }

    public static func digits(_ code: String) -> Int { ["JPY", "KRW", "VND", "CLP"].contains(code) ? 0 : 2 }

    public static func text(_ amount: Decimal, _ code: String) -> String { symbol(code) + number(amount, digits: digits(code), grouping: true) }

    /// 输入框里用，没有符号和千分位
    public static func plainText(_ amount: Decimal, _ code: String) -> String { amount > 0 ? number(amount, digits: digits(code), grouping: false) : "" }

    public static func number(_ amount: Decimal, digits: Int, grouping: Bool) -> String {
        var value = amount, rounded = Decimal()
        NSDecimalRound(&rounded, &value, digits, .plain)
        let parts = NSDecimalNumber(decimal: abs(rounded)).description(withLocale: plain).split(separator: ".", omittingEmptySubsequences: false)
        var whole = String(parts[0])
        if grouping, whole.count > 3 {
            let digits = Array(whole)
            whole = digits.indices.map { ($0 > 0 && (digits.count - $0) % 3 == 0 ? "," : "") + String(digits[$0]) }.joined()
        }
        let tail = parts.count > 1 ? String(parts[1]) : ""
        return (rounded < 0 ? "-" : "") + whole + (digits > 0 ? "." + tail + String(repeating: "0", count: max(0, digits - tail.count)) : "")
    }

    /// 用户手打的金额。看不懂就返回 nil，不猜。
    public static func parse(_ text: String) -> Decimal? {
        // 全角的数字和标点换成半角。不用系统的转换：它一用就常驻一张 0.7 MB 的表
        let half = String(String.UnicodeScalarView(text.unicodeScalars.map { (0xFF01...0xFF5E).contains($0.value) ? Unicode.Scalar($0.value - 0xFEE0)! : $0.value == 0x3000 ? " " : $0 }))
        let clean = half.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: ",", with: "")
        let parts = clean.split(separator: ".", omittingEmptySubsequences: false)
        guard (1...2).contains(parts.count), !parts[0].isEmpty, parts[0].count <= 12, parts.allSatisfy({ $0.allSatisfy(\.isASCIIDigit) }), parts.count == 1 || parts[1].count <= 2,
              let value = Decimal(string: clean.hasSuffix(".") ? String(clean.dropLast()) : clean, locale: plain), value > 0 else { return nil }
        return value
    }
}

extension Character {
    var isASCIIDigit: Bool { ("0"..."9").contains(self) }
}
