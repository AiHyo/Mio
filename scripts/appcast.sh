#!/bin/zsh
# 写一份签好名的更新清单。用法：scripts/appcast.sh <安装包> <版本号> <构建号> <下载网址> <私钥文件> <清单存到哪>
set -e
cd "${0:a:h}/.."; tool=$(ls -d .build/{artifacts,check/artifacts}/app/Sparkle/bin/sign_update(N) | head -1)
sign=$($tool --ed-key-file $5 $1)
cat > $6 <<X
<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:sparkle="http://www.andymatuschak.org/xml-namespaces/sparkle"><channel><title>Mio</title><item>
<title>$2</title><pubDate>$(LC_ALL=C date -u '+%a, %d %b %Y %H:%M:%S +0000')</pubDate>
<sparkle:version>$3</sparkle:version><sparkle:shortVersionString>$2</sparkle:shortVersionString><sparkle:minimumSystemVersion>26.0</sparkle:minimumSystemVersion>
<enclosure url="$4" type="application/octet-stream" $sign/>
</item></channel></rss>
X
$tool --ed-key-file $5 $6 >/dev/null
