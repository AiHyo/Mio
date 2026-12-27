# 工具都在一个文件夹里，不进 shell 设置。用法：. scripts/env.sh
export MIO_DEV=${MIO_DEV:-$HOME/Library/Developer/Mio}
export RUSTUP_HOME=$MIO_DEV/rustup CARGO_HOME=$MIO_DEV/cargo CARGO_TARGET_DIR=$MIO_DEV/target
export PATH=$CARGO_HOME/bin:$(echo "$MIO_DEV"/downloads/llvm/llvm-mingw-*/bin):$PATH
