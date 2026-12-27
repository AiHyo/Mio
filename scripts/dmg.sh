#!/bin/zsh
# 把 build/Mio.app 装进 dmg，成品是 build/Mio-版本号.dmg。先运行 scripts/build.sh。需要 uv，窗口由 dmgbuild 排好，不用打开访达
# 有更新用的私钥时，再写一份签好名的更新清单 build/appcast.xml。发布时两个文件一起传，装着的 Mio 靠清单知道有新版
set -e
cd "${0:a:h}/.."
app=build/Mio.app; codesign --verify --deep --strict $app
info() { /usr/libexec/PlistBuddy -c "Print $1" $app/Contents/Info.plist }
version=$(info CFBundleShortVersionString); out=build/Mio-$version.dmg
uvx --from dmgbuild==2.0.0 dmgbuild -s scripts/dmg.py Mio $out >/dev/null
# 从装好的 dmg 里再查一次签名，打包时多写一个标记都会让别人打不开
at=$(mktemp -d); hdiutil attach -quiet -nobrowse -readonly -mountpoint $at $out; codesign --verify --deep --strict $at/Mio.app || { hdiutil detach -quiet $at; exit 1 }; hdiutil detach -quiet $at
hdiutil verify -quiet $out; print "$out  $(du -h $out | cut -f1)"
key=${MIO_IDENTITY:-$HOME/Library/Application Support/Mio Signing}/update-key; [[ -f $key ]] || exit 0
# 私钥和应用里的公钥对不上，装着的 Mio 就都更新不了
public=$({ printf '\x30\x2e\x02\x01\x00\x30\x05\x06\x03\x2b\x65\x70\x04\x22\x04\x20'; base64 -d < $key } | openssl pkey -inform DER -pubout -outform DER | tail -c 32 | base64)
[[ $public == $(info SUPublicEDKey) ]] || { print "更新用的私钥和 Info.plist 里的公钥不是一对"; exit 1 }
scripts/appcast.sh $out $version $(info CFBundleVersion) https://github.com/AiHyo/Mio/releases/download/v$version/${out:t} $key build/appcast.xml; print build/appcast.xml
