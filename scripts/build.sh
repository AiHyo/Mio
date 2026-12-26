#!/bin/zsh
# 生成 Mio.app，成品在 build/ 里。用法：scripts/build.sh [release|debug|check]
#   release 正式版；debug 开发版，能照脚本演练；check 和正式版同样优化，但能演练，用来量占用
set -e
cd "${0:a:h}/.."
mode=${1:-release}; out=build/Mio.app; flags=(-c release)
case $mode in
  debug) out=build/Mio-dev.app; flags=(-c debug) ;;
  check) out=build/Mio-check.app; flags=(-c release --scratch-path .build/check -Xswiftc -DREHEARSAL) ;;
esac
# 只装了命令行工具时，27 版 SDK 缺 SwiftUI 需要的插件，用 26.5 版；装了 Xcode 就用默认的
sdk=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk
[[ $(xcode-select -p) == */CommandLineTools && -d $sdk ]] && flags+=(--sdk $sdk)
log=$(swift build $flags --product Mio 2>&1 && swift build $flags --product MioRead 2>&1 && swift build $flags --product MioPic 2>&1) || { print -r -- $log | sed -E 's/\x1b\[[0-9;]*m//g' | grep -E 'error:' | sort -u | cut -c1-300; exit 1 }
bin=$(swift build $flags --show-bin-path)
rm -rf $out && mkdir -p $out/Contents/{MacOS,Resources}
cp $bin/{Mio,MioRead,MioPic} $out/Contents/MacOS/; cp Resources/Info.plist $out/Contents/
/usr/bin/python3 -c 'import sys, zlib; z = zlib.compressobj(9, zlib.DEFLATED, -15); sys.stdout.buffer.write(z.compress(sys.stdin.buffer.read()) + z.flush())' < Resources/brands.json > $out/Contents/Resources/brands.z; [[ -d Resources/Languages ]] && cp -R Resources/Languages $out/Contents/Resources/
[[ -f Resources/AppIcon.icns ]] && cp Resources/AppIcon.icns $out/Contents/Resources/
[[ $mode == debug ]] || strip -rSTx $out/Contents/MacOS/{Mio,MioRead,MioPic} 2>/dev/null
# 开发版用另一个标识，不和正式版抢设置、通知和钥匙串
[[ $mode == release ]] || /usr/libexec/PlistBuddy -c "Set CFBundleIdentifier io.github.aihyo.Mio.dev" -c "Set CFBundleName Mio-$mode" $out/Contents/Info.plist
/usr/libexec/PlistBuddy -c "Set CFBundleVersion $(git rev-list --count HEAD 2>/dev/null || print 1)" $out/Contents/Info.plist
# 正式版：有自己的证书就用它签（scripts/identity.sh 做的），没有就用临时签名，更新后 macOS 会重新问钥匙串的密码
sign=(--sign -); id=${MIO_IDENTITY:-$HOME/Library/Application Support/Mio Signing}
[[ $mode == debug ]] || sign+=(--options runtime)
if [[ $mode == release && -f $id/identity ]]; then
  chain=$id/Mio.keychain-db; print "unlock-keychain -p $(<$id/password) \"$chain\"" | security -i
  sign=(--sign $(<$id/identity) --keychain $chain --options runtime --timestamp=none)
  # 替 Mio 读密码的小程序只编一次、签一次，以后原样抄进来：它的指纹不变，macOS 就不会再问。源码变了才重做
  key=$id/Mio.xpc; sum=$(cat Sources/MioKey/main.swift Resources/MioKey.plist | shasum -a 256 | cut -c1-64)
  # 存着的那份得是这张证书签的，否则 Mio 和它互相不认
  ours() { codesign --verify --strict -R="identifier \"io.github.aihyo.Mio.key\" and certificate leaf = H\"$(<$id/identity)\"" $1 2>/dev/null }
  if [[ ! -d $key || $(<$id/Mio.xpc.sum) != $sum ]] || ! ours $key; then
    [[ -d $key ]] && { print "读密码的小程序换了，更新后 macOS 会再问一次密码"; mv $key "$key.$(date +%s)" }
    swift build $flags --product MioKey >/dev/null 2>&1; new=$id/.Mio.xpc; rm -rf $new; mkdir -p $new/Contents/MacOS
    cp $bin/MioKey $new/Contents/MacOS/; cp Resources/MioKey.plist $new/Contents/Info.plist; strip -rSTx $new/Contents/MacOS/MioKey 2>/dev/null
    codesign --force $sign $new 2>/dev/null; ours $new; mv $new $key; print $sum > $id/Mio.xpc.sum
  fi
  mkdir -p $out/Contents/XPCServices; cp -R $key $out/Contents/XPCServices/
fi
# 先签里面的小程序，再签整个应用
name=$(/usr/libexec/PlistBuddy -c "Print CFBundleIdentifier" $out/Contents/Info.plist)
codesign --force $sign -i $name.read $out/Contents/MacOS/MioRead 2>/dev/null
codesign --force $sign -i $name.pic $out/Contents/MacOS/MioPic 2>/dev/null
codesign --force $sign $out 2>/dev/null
[[ -z $chain ]] || security lock-keychain $chain
codesign --verify --deep --strict $out
print "$out  $(du -sh $out | cut -f1)$([[ -d $out/Contents/XPCServices ]] && print '  用自己的证书签名')"
