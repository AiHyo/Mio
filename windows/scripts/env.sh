# 工具都在一个文件夹里，不进 shell 设置。用法：. scripts/env.sh
export MIO_DEV=${MIO_DEV:-$HOME/Library/Developer/Mio}
export RUSTUP_HOME=$MIO_DEV/rustup CARGO_HOME=$MIO_DEV/cargo CARGO_TARGET_DIR=$MIO_DEV/target
export PATH=$CARGO_HOME/bin:$(echo "$MIO_DEV"/downloads/llvm/llvm-mingw-*/bin):$PATH
# 报错信息里会带上源代码的路径，换掉本机的文件夹名
for t in AARCH64 X86_64; do export CARGO_TARGET_${t}_PC_WINDOWS_GNULLVM_RUSTFLAGS="--remap-path-prefix=$CARGO_HOME/registry/src= --remap-path-prefix=$RUSTUP_HOME= --remap-path-prefix=$HOME="; done
