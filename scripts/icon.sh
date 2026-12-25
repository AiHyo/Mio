#!/bin/zsh
# 重新生成应用图标 Resources/AppIcon.icns。图案在 Sources/Mio/Art/IconArt.swift。
set -e
cd "${0:a:h}/.."
scripts/build.sh debug >/dev/null
work=$(mktemp -d); set_=$work/AppIcon.iconset; mkdir $set_
{ print appicon; sleep 1.2; print "shot $work/art.png"; } | MIO_HOME=$work/home MIO_REHEARSE=quiet build/Mio-dev.app/Contents/MacOS/Mio >/dev/null
# 256 和 512 的一倍图，和 128、256 的两倍图一模一样，不重复放
for s in 16 32 128 256 512; do
  [[ $s -gt 128 ]] || sips -s format png -z $s $s $work/art.png --out $set_/icon_${s}x$s.png >/dev/null
  sips -s format png -z $((s * 2)) $((s * 2)) $work/art.png --out $set_/icon_${s}x$s@2x.png >/dev/null
done
iconutil -c icns $set_ -o Resources/AppIcon.icns; scripts/icns.py Resources/AppIcon.icns
print "Resources/AppIcon.icns  $(du -h Resources/AppIcon.icns | cut -f1)"; [[ -n $1 ]] && cp -R $set_ $1; rm -rf $work
