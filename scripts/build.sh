#!/bin/zsh
# 生成 Mio.app。用法：scripts/build.sh [release|debug]，成品在 build/ 里
set -e
cd "${0:a:h}/.."
mode=${1:-release}; out=build/Mio.app; [[ $mode == debug ]] && out=build/Mio-dev.app
# 只装了命令行工具时，27 版 SDK 缺 SwiftUI 需要的插件，用 26.5 版；装了 Xcode 就用默认的
sdk=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk
flags=(-c $mode --product Mio); [[ $(xcode-select -p) == */CommandLineTools && -d $sdk ]] && flags+=(--sdk $sdk)
swift build $flags 2>&1 | sed -E 's/\x1b\[[0-9;]*m//g' | grep -E 'error:|warning: (var|imm|unused)' | sort -u | cut -c1-300 || true
bin=$(swift build $flags --show-bin-path)/Mio
[[ -x $bin ]] || { print "没有编译成功"; exit 1 }
rm -rf $out && mkdir -p $out/Contents/{MacOS,Resources}
cp $bin $out/Contents/MacOS/Mio; cp Resources/Info.plist $out/Contents/
cp Resources/brands.json $out/Contents/Resources/; [[ -d Resources/Languages ]] && cp -R Resources/Languages $out/Contents/Resources/
[[ -f Resources/AppIcon.icns ]] && cp Resources/AppIcon.icns $out/Contents/Resources/
if [[ $mode == release ]] { strip -rSTx $out/Contents/MacOS/Mio 2>/dev/null } else {
  # 开发版用另一个标识，不和正式版抢设置、通知和钥匙串
  /usr/libexec/PlistBuddy -c "Set CFBundleIdentifier io.github.aihyo.Mio.dev" -c "Set CFBundleName Mio-dev" $out/Contents/Info.plist
}
/usr/libexec/PlistBuddy -c "Set CFBundleVersion $(git rev-list --count HEAD 2>/dev/null || print 1)" $out/Contents/Info.plist
codesign --force --sign "${MIO_SIGN:--}" $out 2>/dev/null
print "$out  $(du -sh $out | cut -f1)"
