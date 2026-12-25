#!/bin/zsh
# 给 Mio 做一张只在这台 Mac 上用的签名证书。做一次就够，以后 scripts/build.sh 会自动用它。
#   scripts/identity.sh           做证书；已经有了就什么都不动
#   scripts/identity.sh --check   看看有没有、能不能用
# 有了它，以后更新 Mio，macOS 不会再问钥匙串的密码。
# 所有东西都在一个文件夹里，不放进“登录”钥匙串，也不改系统的信任设置。这个文件夹不要给别人：
# 拿到它，就能签出一个冒充 Mio 的程序。不想要了，把文件夹移到废纸篓，下次构建会变回临时签名。
set -e
home=${MIO_IDENTITY:-$HOME/Library/Application Support/Mio Signing}; chain=$home/Mio.keychain-db; ssl=/usr/bin/openssl
if [[ -f $home/identity ]]; then
  print "unlock-keychain -p $(<$home/password) \"$chain\"" | security -i
  security find-identity -p codesigning $chain | grep -q "$(<$home/identity)" && print "证书在，能用：$home" || { print "证书坏了：$home"; exit 1 }
  exit
fi
[[ ${1:-} == --check ]] && { print "还没有证书"; exit 1 }
umask 077; mkdir -p $home; tmp=$(mktemp -d "$home/.new-XXXXXX"); trap 'rm -f $tmp/{key,cert}.pem $tmp/id.p12; rmdir $tmp 2>/dev/null' EXIT
$ssl rand -hex 24 > $home/password; pass=$(<$home/password)
print "[req]\ndistinguished_name=n\nx509_extensions=x\nprompt=no\n[n]\nCN=Mio Local Signing\n[x]\nbasicConstraints=critical,CA:false\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=critical,codeSigning" |
  $ssl req -x509 -newkey rsa:2048 -sha256 -days 7300 -nodes -config /dev/stdin -keyout $tmp/key.pem -out $tmp/cert.pem 2>/dev/null
$ssl pkcs12 -export -inkey $tmp/key.pem -in $tmp/cert.pem -out $tmp/id.p12 -passout file:$home/password -name "Mio Local Signing"
# 私钥只许 codesign 用
print "create-keychain -p $pass \"$chain\"\nset-keychain-settings \"$chain\"\nunlock-keychain -p $pass \"$chain\"\nimport \"$tmp/id.p12\" -k \"$chain\" -P $pass -T /usr/bin/codesign\nset-key-partition-list -S apple-tool:,apple: -s -k $pass \"$chain\"" | security -i >/dev/null
security find-identity -p codesigning $chain | awk '/Mio Local Signing/ {print $2; exit}' > $home/identity
[[ -s $home/identity ]] || { print "没做成"; exit 1 }
cat > $home/说明.txt <<'T'
这里是 Mio 的签名证书，只在这台 Mac 上用。

有了它，更新 Mio 之后 macOS 不会再问钥匙串的密码。
不要把这个文件夹给别人：拿到它，就能签出一个冒充 Mio 的程序。
不想要了，把整个文件夹移到废纸篓就行。下次更新 Mio 时，macOS 会再问一次密码。

Mio.keychain-db  证书和私钥
password         打开上面那个文件用的密码，随机生成的
identity         证书的编号
Mio.xpc          替 Mio 读密码的小程序，第一次构建时放进来，以后原样抄进每个新版本
T
print "证书做好了：$home"
