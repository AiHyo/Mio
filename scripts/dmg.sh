#!/bin/zsh
# 把 build/Mio.app 装进 dmg，成品是 build/Mio-版本号.dmg。先运行 scripts/build.sh。需要 uv，窗口由 dmgbuild 排好，不用打开访达
set -e
cd "${0:a:h}/.."
app=build/Mio.app; codesign --verify --deep --strict $app
out=build/Mio-$(/usr/libexec/PlistBuddy -c 'Print CFBundleShortVersionString' $app/Contents/Info.plist).dmg
uvx --from dmgbuild==2.0.0 dmgbuild -s scripts/dmg.py Mio $out >/dev/null
# 从装好的 dmg 里再查一次签名，打包时多写一个标记都会让别人打不开
at=$(mktemp -d); hdiutil attach -quiet -nobrowse -readonly -mountpoint $at $out; codesign --verify --deep --strict $at/Mio.app || { hdiutil detach -quiet $at; exit 1 }; hdiutil detach -quiet $at
hdiutil verify -quiet $out; print "$out  $(du -h $out | cut -f1)"
