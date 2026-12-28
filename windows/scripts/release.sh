#!/bin/zsh
# 做 Windows 版的安装包和签好名的更新清单，放进 build/。发布时两个一起传到同一次发布里，清单的名字不能改：装着的 Mio 靠它知道有新版。
# 每次发布都要带上它，只更新 Mac 版时，把上一次的清单再传一遍。
set -e
cd "${0:a:h}/.."; . scripts/env.sh
version=$(awk -F'"' '/^version/ {print $2; exit}' Cargo.toml); name=Mio-$version-Windows.exe
[[ $(scripts/key.sh) == $(awk -F'"' '/^const KEY/ {print $2}' app/src/shell/update.rs) ]] || { print "私钥和程序里的公钥对不上"; exit 1 }
cargo build --release -p mio --target x86_64-pc-windows-gnullvm
mkdir -p build; cp $CARGO_TARGET_DIR/x86_64-pc-windows-gnullvm/release/Mio.exe build/$name
python3 scripts/sign.py build/$name $version https://github.com/AiHyo/Mio/releases/download/v$version/$name "${MIO_IDENTITY:-$HOME/Library/Application Support/Mio Signing}/windows-update-key" build/mio-windows.json
print build/$name build/mio-windows.json
