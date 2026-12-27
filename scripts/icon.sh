#!/bin/zsh
# 重新生成应用图标 Resources/AppIcon.icns。图案在 Sources/Mio/Art/IconArt.swift。
set -e
cd "${0:a:h}/.."
scripts/build.sh debug >/dev/null
work=$(mktemp -d); set_=$work/AppIcon.iconset; mkdir $set_
print "appicon $set_" | MIO_HOME=$work/home MIO_REHEARSE=quiet build/Mio-dev.app/Contents/MacOS/Mio >/dev/null
iconutil -c icns $set_ -o Resources/AppIcon.icns; scripts/icns.py Resources/AppIcon.icns
print "Resources/AppIcon.icns  $(du -h Resources/AppIcon.icns | cut -f1)"; [[ -n $1 ]] && cp -R $set_ $1; rm -rf $work
