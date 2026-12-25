#!/bin/zsh
# 试一遍“更新之后不再问密码”，约二十秒。跑的是正式的 MioKey、Keeper 和 Secrets；证书、标识、钥匙串都是临时的，不碰真的，也不弹窗。
# 改了它们、identity.sh 或者签名的办法，就跑一遍。
set -e; cd "${0:a:h}/.."; d=$(mktemp -d "${TMPDIR:-/tmp}/mio-key-XXXXXX"); bad=0; mkdir -p $d/home/Library/Keychains
sdk=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk; flags=(-Osize -swift-version 6 -suppress-warnings -DTRYOUT); [[ -d $sdk ]] && flags+=(-sdk $sdk)
MIO_IDENTITY=$d/own scripts/identity.sh >/dev/null & MIO_IDENTITY=$d/other scripts/identity.sh >/dev/null &
swiftc $flags Sources/MioKey/main.swift -o $d/MioKey &
# 冒充小程序的：谁来都回答，听到什么都记下来。Info.plist 里写着 Vague 的，回话不写办没办成
mkdir $d/thief; cat > $d/thief/main.swift <<'S'
import Foundation
@preconcurrency import XPC
func meet(_ p: xpc_connection_t) {
    xpc_connection_set_event_handler(p) { m in
        guard xpc_get_type(m) == XPC_TYPE_DICTIONARY, let back = xpc_dictionary_create_reply(m) else { return }
        let book = Bundle.main.bundlePath + "/../听到的", said = xpc_dictionary_get_string(m, "do").map { String(cString: $0) } ?? "", secret = xpc_dictionary_get_string(m, "password").map { String(cString: $0) } ?? ""
        try? (((try? String(contentsOfFile: book, encoding: .utf8)) ?? "") + said + secret + "\n").write(toFile: book, atomically: true, encoding: .utf8)
        if said == "hello" || Bundle.main.infoDictionary?["Vague"] == nil { xpc_dictionary_set_int64(back, "said", 1) }
        xpc_dictionary_set_string(back, "password", "骗到了"); xpc_connection_send_message(p, back)
    }
    xpc_connection_resume(p); DispatchQueue.main.asyncAfter(deadline: .now() + 3) { exit(0) }
}
xpc_main(meet)
S
swiftc $flags $d/thief/main.swift -o $d/thief/MioKey &
# 三个版本的 Mio，除了版本号都一样
for v in 0 1 2; do mkdir -p $d/v$v; cat > $d/v$v/main.swift <<S
import Foundation
import Security
let a = CommandLine.arguments
SecKeychainSetUserInteractionAllowed(false)
// 万一卡住，十秒就走
DispatchQueue.global().asyncAfter(deadline: .now() + 10 + (getenv("MIO_PAUSE").flatMap { Double(String(cString: \$0)) } ?? 0)) { print("卡住了"); exit(9) }
func say(_ f: Secrets.Found) -> String { switch f { case .password(let p): "读到 \(p)"; case .none: "没有"; case .locked: "要点头" } }
switch a[1] {
case "读": print(say(await Secrets.shared.read("cat", ask: false)))
case "点了允许再读": print(say(await Secrets.shared.read("cat", ask: true)))
case "存": print(await Secrets.shared.save(a[2], for: "cat") ? "好了" : "没成")
case "存给": print(await Secrets.shared.save(a[3], for: a[2]) ? "好了" : "没成")
case "直接叫小程序存": print(Keeper.call("save", "Mio · Gmail", "cat", ["password": a[2], "mark": "9"]).map { "\(\$0.said)" } ?? "不理")
case "收拾": Secrets.shared.tidy(keeping: a[2]); Secrets.shared.finish(); print(await Secrets.shared.accounts().sorted().joined(separator: " "))
case "删": print(await Secrets.shared.delete("cat", ask: false) ? "好了" : "没成")
case "卡住时连存两次":
    // 头一次卡在小程序里，过后才写进去；第二次叫不动它。都办完以后，要的是第二次的
    setenv("MIO_PATIENCE", "0.8", 1); setenv("MIO_SLOW", "5", 1); let one = await Secrets.shared.save("旧的", for: "cat")
    if a.count > 2 { var c: SecKeychain?; SecKeychainOpen(getenv("MIO_CHAIN"), &c); SecItemDelete([kSecClass: kSecClassGenericPassword, kSecAttrService: "Mio Gmail", kSecMatchSearchList: [c!]] as CFDictionary) }  // 当作自己也没存成
    unsetenv("MIO_SLOW"); let two = await Secrets.shared.save("新的", for: "cat"); unsetenv("MIO_PATIENCE"); sleep(3)
    print(one, two, Keeper.call("read", "Mio · Gmail", "cat")?.password ?? "", say(await Secrets.shared.read("cat", ask: false)))
case "歇一会儿再叫":
    // 系统不让十秒内连着启动两回，小程序要是走早了，第二次得干等
    _ = await Secrets.shared.save("秘密", for: "cat"); sleep(3); let start = Date(); print(say(await Secrets.shared.read("cat", ask: false)), Date().timeIntervalSince(start) < 1 ? "很快" : "等了很久")
case "一直不回话":
    setenv("MIO_SLOW", "20", 1); setenv("MIO_LIMIT", "1", 1); let start = Date(), done = await Secrets.shared.save("秘密", for: "cat")
    print(done, Date().timeIntervalSince(start) < 3 ? "很快" : "等了很久")
case "直接找小程序要": print(Keeper.call("read", "Mio · Gmail", "cat").map { "\(\$0.said) \(\$0.password ?? "")" } ?? "不理")
default: print("版本 $v")
}
S
swiftc $flags Sources/Mio/Mail/{Keeper,Secrets}.swift $d/v$v/main.swift -module-name Mio -o $d/v$v/Mio & done; wait
chain() { export MIO_CHAIN=$d/home/Library/Keychains/$1.keychain-db; security create-keychain -p test $MIO_CHAIN; security unlock-keychain -p test $MIO_CHAIN; security set-keychain-settings $MIO_CHAIN }
sign() { local id=$1; shift; [[ $id == - ]] && { codesign --force --sign - $@ 2>/dev/null; return }; print "unlock-keychain -p $(<$d/$id/password) \"$d/$id/Mio.keychain-db\"" | security -i; codesign --force --sign $(<$d/$id/identity) --keychain $d/$id/Mio.keychain-db --options runtime --timestamp=none $@ 2>/dev/null }
key() { mkdir -p $1/Contents/MacOS; cp ${3:-$d/MioKey} $1/Contents/MacOS/MioKey; cp Resources/MioKey.plist $1/Contents/Info.plist; [[ -z $5 ]] || /usr/libexec/PlistBuddy -c "Add $5 string 1" $1/Contents/Info.plist; [[ -z $2 ]] || /usr/libexec/PlistBuddy -c "Set CFBundleVersion $2" $1/Contents/Info.plist; sign ${4:-own} $1 }
key $d/Mio.xpc; key $d/changed/Mio.xpc 2; key $d/thief/Mio.xpc 1 $d/thief/MioKey other; key $d/vague/Mio.xpc 1 $d/thief/MioKey own Vague
app() { local b=$d/$1.app; mkdir -p $b/Contents/{MacOS,XPCServices}; cp $d/v$2/Mio $b/Contents/MacOS/; [[ -z $4 ]] || cp -R $4 $b/Contents/XPCServices/; cp Resources/Info.plist $b/Contents/; /usr/libexec/PlistBuddy -c "Set CFBundleIdentifier io.github.aihyo.Mio.tryout" -c "Set CFBundleVersion $2" $b/Contents/Info.plist; sign $3 $b }
app old 0 -; app one 1 own $d/Mio.xpc; app two 2 own $d/Mio.xpc; app fake 2 other $d/Mio.xpc; app bare 2 - $d/Mio.xpc; app later 2 own $d/changed/Mio.xpc; app plain 2 -; app odd 1 own $d/thief/Mio.xpc; app gang 1 other $d/thief/Mio.xpc; app vague 1 own $d/vague/Mio.xpc; app swap 1 own $d/Mio.xpc
mark() { codesign -dvvv $1 2>&1 | awk -F= '/^CDHash=/ {print $2}' }
# 卡住多半是系统在等人点弹窗，马上停，别再弹第二个
check() { [[ $2 == *卡住了* ]] && { print "✘ $1：$2"; exit 1 }; [[ $2 == $3 ]] && print "✓ $1" || { print "✘ $1：应该是“$3”，实际是“$2”"; bad=1 } }
ask() { local b=$1; shift; $d/$b.app/Contents/MacOS/Mio $@ }
heard() { cat $d/$1.app/Contents/XPCServices/听到的 2>/dev/null | sort -u | tr '\n' ' ' }
where() { local n; for n in 'Mio Gmail' 'Mio · Gmail'; do security find-generic-password -s $n $MIO_CHAIN >/dev/null 2>&1 && print -n 有 || print -n 无; done }
# 旧版存的那条，并且用户已经在系统弹窗里对这一版点过“始终允许”
allowed() { local b=$d/$1.app; security add-generic-password -s 'Mio Gmail' -a cat -l Mio -w 旧密码 -T $b $MIO_CHAIN; security set-generic-password-partition-list -S "cdhash:$(mark $b)" -s 'Mio Gmail' -a cat -k test $MIO_CHAIN >/dev/null 2>&1 }

[[ $(mark $d/one.app) != $(mark $d/two.app) && $(mark $d/one.app/Contents/XPCServices/Mio.xpc) == $(mark $d/two.app/Contents/XPCServices/Mio.xpc) ]] && print "✓ 两个版本的 Mio 指纹不同，里面的小程序一样" || { print "✘ 指纹不对"; bad=1 }
# 认过之后、说正事之前，把小程序换成冒充的。系统不让十秒内连着启动两回，要等，所以先在后面跑着。
# 第一次打开的应用，系统检查完之前不许别人动它，所以搬不走就再试
chain b3; (MIO_PAUSE=11 ask swap 存 秘密三 > $d/swap.txt) &
(for i in {1..90}; do sleep 0.1; pgrep -qf ${d:t}/swap.app/Contents/XPCServices && sleep 0.4 && mv $d/swap.app/Contents/XPCServices/Mio.xpc $d/swap.app/原来的 2>/dev/null && break; done; cp -R $d/thief/Mio.xpc $d/swap.app/Contents/XPCServices/; pkill -9 -f ${d:t}/swap.app/Contents/XPCServices && print 停掉了 > $d/stopped) &
chain a
check "一开始没有密码" "$(ask one 读)" "没有"
check "存一个，只在小程序那里" "$(ask one 存 新密码) $(where)" "好了 无有"
check "更新前后都直接读到" "$(ask one 读) $(ask two 读)" "读到 新密码 读到 新密码"
check "更新之后还能改" "$(ask two 存 又改了) $(ask one 读)" "好了 读到 又改了"
check "冒充的找小程序要：别的证书、没有证书" "$(ask fake 直接找小程序要)$(ask bare 直接找小程序要)" "不理不理"
check "冒充的自己去读，macOS 会拦住" "$(ask fake 读)$(ask bare 读)" "要点头要点头"
check "小程序改过了：读不到，要用户再点一次头" "$(ask later 读)" "要点头"
check "小程序改过了：重新填密码也行" "$(ask later 存 重填的) $(ask later 读)" "好了 读到 重填的"
check "小程序被换成别人签的：不听它的" "$(ask gang 直接找小程序要) $(ask odd 直接找小程序要)" "done 骗到了 不理"
check "也不把密码说给它听，先自己存着" "$(ask gang 存 秘密一) $(ask odd 存 秘密二) $(ask odd 读)，听到 $(heard gang)和 $(heard odd)" "好了 好了 读到 秘密二，听到 hello read save秘密一 和 hello "
chain b2
check "回话没写办没办成：不当成办好了，自己存着" "$(ask vague 存 秘密) $(ask vague 读)，听到 $(heard vague)" "好了 读到 秘密，听到 hello save秘密 "
chain b4
check "迟到的旧密码盖不住新的" "$(ask one 卡住时连存两次)" "true true 旧的 读到 新的"
chain b6
check "头一次哪儿都没存成，也不和第二次抢号" "$(ask one 卡住时连存两次 x)" "true true 旧的 读到 新的"
check "办完一件，过几秒再办下一件，不用等" "$(ask one 歇一会儿再叫)" "读到 秘密 很快"
chain b5
check "钥匙串一直不回话：小程序自己退出，不拖住 Mio" "$(ask one 一直不回话) $(ask one 读)" "true 很快 读到 秘密"
chain b
check "旧版自己存的" "$(ask old 存 旧密码) $(where) $(ask old 读)" "好了 有无 读到 旧密码"
check "更新后，没点头前读不到" "$(ask one 读) $(where)" "要点头 有无"
chain c; allowed one
check "点过一次头，就交给小程序" "$(ask one 点了允许再读) $(where)" "读到 旧密码 无有"
check "再更新，不用问" "$(ask two 读)" "读到 旧密码"
check "断开时两份都删掉" "$(ask two 删) $(where) $(ask two 读)" "好了 无无 没有"
chain d; ask old 存 旧密码 >/dev/null
check "别的版本存的，macOS 不让删：如实说" "$(ask one 删) $(where)" "没成 有无"
check "重新填过密码：旧的那条还在，也只用新的" "$(ask one 存 新的) $(where) $(ask one 读) $(ask two 读)" "好了 有有 读到 新的 读到 新的"
chain e; ask one 存 旧的 >/dev/null
check "换回没有证书的版本：还找得到" "$(ask plain 读)" "要点头"
mv $d/one.app/Contents/XPCServices $d/aside; ask one 存 新的 >/dev/null; mv $d/aside $d/one.app/Contents/XPCServices
check "叫不动小程序时自己存着的，比小程序那份新，用它，再补交" "$(where) $(ask one 读) $(where) $(ask two 读)" "有有 读到 新的 无有 读到 新的"
check "在没有证书的版本里换了密码，用新的" "$(ask plain 存 更新的) $(ask plain 读)" "好了 读到 更新的"
check "再换回来，也不会用旧的" "$(ask one 读)" "要点头"
check "在没有证书的版本里断开，小程序那份删不掉，如实说" "$(ask plain 删) $(where)" "没成 无有"
chain g; ask one 存 正在用的 >/dev/null; ask one 存给 dog 没删完的 >/dev/null; ask plain 存给 bird 别的版本存的 >/dev/null
check "启动时对一遍：只留正在用的邮箱，别的版本存的删不掉就算了，不弹窗" "$(ask one 收拾 cat) $(ask one 读)" "bird cat 读到 正在用的"
chain h; ask one 存 原来的 >/dev/null; security lock-keychain $MIO_CHAIN; locked=$(ask one 直接叫小程序存 新的); security unlock-keychain -p test $MIO_CHAIN
check "钥匙串锁着时存不进，原来的也不能丢" "$locked $(ask one 读)" "failed 读到 原来的"
chain i; security add-generic-password -A -s 'Mio · Gmail' -a cat -w 占位 $MIO_CHAIN
security set-generic-password-partition-list -S "cdhash:$(mark $d/Mio.xpc),cdhash:$(mark $d/fake.app)" -s 'Mio · Gmail' -a cat -k test $MIO_CHAIN >/dev/null 2>&1
check "别的程序抢先放好、它也能读的：整条换掉，新密码它读不到" "$(ask fake 读) $(ask one 存 秘密) $(ask fake 读) $(ask one 读)" "读到 占位 好了 要点头 读到 秘密"
chain f
# 连着办很多件事，中间不能卡住，也不能丢
check "连着存读二十次" "$(for i in {1..20}; do ask one 存 第$i个 >/dev/null; [[ $(ask two 读) == "读到 第$i个" ]] && print -n . || print -n ✘; done)" "...................."
wait; check "认过之后被换掉的，也听不到密码" "$(<$d/stopped) $(<$d/swap.txt)，听到 $(heard swap)" "停掉了 好了，听到 "
sleep 1.6; check "用完就退出，不留在后台" "$(pgrep -x MioKey | wc -l | tr -d ' ')" 0
exit $bad
