#!/bin/zsh
# 做一把给 Windows 新版签名的私钥，已经有了就不动它；打印对应的公钥，写在 app/src/shell/update.rs 里。
# 私钥丢了，装着的 Mio 就再也收不到更新，要另外备份一份。
set -e
key=${MIO_IDENTITY:-$HOME/Library/Application Support/Mio Signing}/windows-update-key; ssl=/usr/bin/openssl
[[ -f $key ]] || { umask 077; mkdir -p ${key:h}; $ssl ecparam -name prime256v1 -genkey -noout -out $key }
$ssl ec -in $key -pubout -outform DER 2>/dev/null | tail -c 64 | xxd -p -c 64
