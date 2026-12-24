#!/bin/zsh
# 跑全部自动测试；有失败就返回非零
cd "${0:a:h}/.." && swift build --build-tests 2>&1 | grep -E 'error:' ; swift test --skip-build 2>&1 | grep -E '✘|error:|Test run' ; exit ${pipestatus[1]}
