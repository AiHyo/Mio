#!/bin/zsh
# 跑全部自动测试，先查翻译有没有漏；有失败就返回非零。用法：scripts/test.sh [只跑名字里有这些字的]
cd "${0:a:h}/.."
scripts/words.py || exit 1
sdk=/Library/Developer/CommandLineTools/SDKs/MacOSX26.5.sdk; flags=()
[[ $(xcode-select -p) == */CommandLineTools && -d $sdk ]] && flags+=(--sdk $sdk)
log=$(swift build $flags --build-tests 2>&1) || { print -r -- $log | sed -E 's/\x1b\[[0-9;]*m//g' | grep -E 'error:' | sort -u | cut -c1-300; exit 1 }
swift test $flags --skip-build ${1:+--filter} $1 2>&1 | grep -E '✘|↳|rror:|Test run|Expectation|unexpected'
exit ${pipestatus[1]}
