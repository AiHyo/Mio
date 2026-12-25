#!/bin/zsh
# 试一遍“更新之后不再问密码”，约十秒。跑的是正式的 MioKey、Keeper 和 Secrets；证书、标识、钥匙串都是临时的，不碰真的，也不弹窗。
# 改了它们、identity.sh 或者签名的办法，就跑一遍。
set -e; cd "${0:a:h}/.."; d=$(mktemp -d "${TMPDIR:-/tmp}/mio-key-XXXXXX"); bad=0; mkdir -p $d/home/Library/Keychains
sdk=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk; flags=(-Osize -swift-version 6 -suppress-warnings -DTRYOUT); [[ -d $sdk ]] && flags+=(-sdk $sdk)
MIO_IDENTITY=$d/own scripts/identity.sh >/dev/null & MIO_IDENTITY=$d/other scripts/identity.sh >/dev/null &
swiftc $flags Sources/MioKey/main.swift -o $d/MioKey &
# 冒充小程序的：谁来都回答，听到什么都记下来
mkdir $d/thief; cat > $d/thief/main.swift <<'S'
import Foundation
@preconcurrency import XPC
func meet(_ p: xpc_connection_t) {
    xpc_connection_set_event_handler(p) { m in
        guard xpc_get_type(m) == XPC_TYPE_DICTIONARY, let back = xpc_dictionary_create_reply(m) else { return }
        let book = Bundle.main.bundlePath + "/../听到的", said = xpc_dictionary_get_string(m, "do").map { String(cString: $0) } ?? "", secret = xpc_dictionary_get_string(m, "password").map { String(cString: $0) } ?? ""
        try? (((try? String(contentsOfFile: book, encoding: .utf8)) ?? "") + said + secret + "\n").write(toFile: book, atomically: true, encoding: .utf8)
        xpc_dictionary_set_int64(back, "said", 0); xpc_dictionary_set_string(back, "password", "骗到了"); xpc_connection_send_message(p, back)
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
DispatchQueue.global().asyncAfter(deadline: .now() + 10) { print("卡住了"); exit(9) }
func say(_ f: Secrets.Found) -> String { switch f { case .password(let p): "读到 \(p)"; case .none: "没有"; case .locked: "要点头" } }
switch a[1] {
case "读": print(say(await Secrets.shared.read("cat", ask: false)))
case "点了允许再读": print(say(await Secrets.shared.read("cat", ask: true)))
case "存": print(await Secrets.shared.save(a[2], for: "cat") ? "好了" : "没成")
case "删": print(await Secrets.shared.delete("cat", ask: false) ? "好了" : "没成")
case "直接找小程序要": print(Keeper.call("read", "Mio · Gmail", "cat").map { "\(\$0.said) \(\$0.password ?? "")" } ?? "不理")
default: print("版本 $v")
}
S
swiftc $flags Sources/Mio/Mail/{Keeper,Secrets}.swift $d/v$v/main.swift -module-name Mio -o $d/v$v/Mio & done; wait
chain() { export MIO_CHAIN=$d/home/Library/Keychains/$1.keychain-db; security create-keychain -p test $MIO_CHAIN; security unlock-keychain -p test $MIO_CHAIN; security set-keychain-settings $MIO_CHAIN }
sign() { local id=$1; shift; [[ $id == - ]] && { codesign --force --sign - $@ 2>/dev/null; return }; print "unlock-keychain -p $(<$d/$id/password) \"$d/$id/Mio.keychain-db\"" | security -i; codesign --force --sign $(<$d/$id/identity) --keychain $d/$id/Mio.keychain-db --options runtime --timestamp=none $@ 2>/dev/null }
key() { mkdir -p $1/Contents/MacOS; cp ${3:-$d/MioKey} $1/Contents/MacOS/MioKey; cp Resources/MioKey.plist $1/Contents/Info.plist; [[ -z $2 ]] || /usr/libexec/PlistBuddy -c "Set CFBundleVersion $2" $1/Contents/Info.plist; sign ${4:-own} $1 }
key $d/Mio.xpc; key $d/changed/Mio.xpc 2; key $d/thief/Mio.xpc 1 $d/thief/MioKey other
app() { local b=$d/$1.app; mkdir -p $b/Contents/{MacOS,XPCServices}; cp $d/v$2/Mio $b/Contents/MacOS/; [[ -z $4 ]] || cp -R $4 $b/Contents/XPCServices/; cp Resources/Info.plist $b/Contents/; /usr/libexec/PlistBuddy -c "Set CFBundleIdentifier io.github.aihyo.Mio.tryout" -c "Set CFBundleVersion $2" $b/Contents/Info.plist; sign $3 $b }
app old 0 -; app one 1 own $d/Mio.xpc; app two 2 own $d/Mio.xpc; app fake 2 other $d/Mio.xpc; app bare 2 - $d/Mio.xpc; app later 2 own $d/changed/Mio.xpc; app plain 2 -; app odd 1 own $d/thief/Mio.xpc; app gang 1 other $d/thief/Mio.xpc
mark() { codesign -dvvv $1 2>&1 | awk -F= '/^CDHash=/ {print $2}' }
# 卡住多半是系统在等人点弹窗，马上停，别再弹第二个
check() { [[ $2 == *卡住了* ]] && { print "✘ $1：$2"; exit 1 }; [[ $2 == $3 ]] && print "✓ $1" || { print "✘ $1：应该是“$3”，实际是“$2”"; bad=1 } }
ask() { local b=$1; shift; $d/$b.app/Contents/MacOS/Mio $@ }
heard() { cat $d/$1.app/Contents/XPCServices/听到的 | sort -u | tr '\n' ' ' }
where() { local n; for n in 'Mio Gmail' 'Mio · Gmail'; do security find-generic-password -s $n $MIO_CHAIN >/dev/null 2>&1 && print -n 有 || print -n 无; done }
# 旧版存的那条，并且用户已经在系统弹窗里对这一版点过“始终允许”
allowed() { local b=$d/$1.app; security add-generic-password -s 'Mio Gmail' -a cat -l Mio -w 旧密码 -T $b $MIO_CHAIN; security set-generic-password-partition-list -S "cdhash:$(mark $b)" -s 'Mio Gmail' -a cat -k test $MIO_CHAIN >/dev/null 2>&1 }

[[ $(mark $d/one.app) != $(mark $d/two.app) && $(mark $d/one.app/Contents/XPCServices/Mio.xpc) == $(mark $d/two.app/Contents/XPCServices/Mio.xpc) ]] && print "✓ 两个版本的 Mio 指纹不同，里面的小程序一样" || { print "✘ 指纹不对"; bad=1 }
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
chain b
check "旧版自己存的" "$(ask old 存 旧密码) $(where) $(ask old 读)" "好了 有无 读到 旧密码"
check "更新后，没点头前读不到" "$(ask one 读) $(where)" "要点头 有无"
chain c; allowed one
check "点过一次头，就交给小程序" "$(ask one 点了允许再读) $(where)" "读到 旧密码 无有"
check "再更新，不用问" "$(ask two 读)" "读到 旧密码"
check "断开时两份都删掉" "$(ask two 删) $(where) $(ask two 读)" "好了 无无 没有"
chain d; ask old 存 旧密码 >/dev/null
check "别的版本存的，macOS 不让删：如实说" "$(ask one 删) $(where)" "没成 有无"
sleep 1.1  # 哪份晚存的，只分得清秒
check "重新填过密码：旧的那条还在，也只用新的" "$(ask one 存 新的) $(where) $(ask one 读) $(ask two 读)" "好了 有有 读到 新的 读到 新的"
chain e; ask one 存 旧的 >/dev/null
check "换回没有证书的版本：还找得到" "$(ask plain 读)" "要点头"
sleep 1.1; mv $d/one.app/Contents/XPCServices $d/aside; ask one 存 新的 >/dev/null; mv $d/aside $d/one.app/Contents/XPCServices
check "叫不动小程序时自己存着的，比小程序那份新，用它，再补交" "$(where) $(ask one 读) $(where) $(ask two 读)" "有有 读到 新的 无有 读到 新的"
sleep 1.1
check "在没有证书的版本里换了密码，用新的" "$(ask plain 存 更新的) $(ask plain 读)" "好了 读到 更新的"
check "再换回来，也不会用旧的" "$(ask one 读)" "要点头"
check "在没有证书的版本里断开，小程序那份删不掉，如实说" "$(ask plain 删) $(where)" "没成 无有"
chain f
# 连着办很多件事，中间不能卡住，也不能丢
check "连着存读二十次" "$(for i in {1..20}; do ask one 存 第$i个 >/dev/null; [[ $(ask two 读) == "读到 第$i个" ]] && print -n . || print -n ✘; done)" "...................."
sleep 1.6; check "用完就退出，不留在后台" "$(pgrep -x MioKey | wc -l | tr -d ' ')" 0
exit $bad
