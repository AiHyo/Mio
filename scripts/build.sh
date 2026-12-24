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
log=$(swift build $flags --product Mio 2>&1 && swift build $flags --product MioRead 2>&1) || { print -r -- $log | sed -E 's/\x1b\[[0-9;]*m//g' | grep -E 'error:' | sort -u | cut -c1-300; exit 1 }
bin=$(swift build $flags --show-bin-path)
rm -rf $out && mkdir -p $out/Contents/{MacOS,Resources}
cp $bin/{Mio,MioRead} $out/Contents/MacOS/; cp Resources/Info.plist $out/Contents/
cp Resources/brands.json $out/Contents/Resources/; [[ -d Resources/Languages ]] && cp -R Resources/Languages $out/Contents/Resources/
[[ -f Resources/AppIcon.icns ]] && cp Resources/AppIcon.icns $out/Contents/Resources/
[[ $mode == debug ]] || strip -rSTx $out/Contents/MacOS/{Mio,MioRead} 2>/dev/null
# 开发版用另一个标识，不和正式版抢设置、通知和钥匙串
[[ $mode == release ]] || /usr/libexec/PlistBuddy -c "Set CFBundleIdentifier io.github.aihyo.Mio.dev" -c "Set CFBundleName Mio-$mode" $out/Contents/Info.plist
/usr/libexec/PlistBuddy -c "Set CFBundleVersion $(git rev-list --count HEAD 2>/dev/null || print 1)" $out/Contents/Info.plist
# 先签里面的小程序，再签整个应用
codesign --force --sign "${MIO_SIGN:--}" -i $(/usr/libexec/PlistBuddy -c "Print CFBundleIdentifier" $out/Contents/Info.plist).read $out/Contents/MacOS/MioRead 2>/dev/null
codesign --force --sign "${MIO_SIGN:--}" $out 2>/dev/null
print "$out  $(du -sh $out | cut -f1)"
