# Mio

轻量的提醒工具，在 Mac 的菜单栏、Windows 的任务栏里待着：订阅扣款前提醒你，Gmail 来了新邮件马上通知你。数据只留在本机，平时几乎不占资源。

![四种花色：小灰耳、奶油、杏色虎斑、蓝灰](docs/cats.png)

![面板：订阅页、看一封信、深色的邮件页](docs/panel.png)
![猫送来的扣款提醒和新邮件通知](docs/card.png)
![管理窗口的银行卡页，和点开的一张卡](docs/bank-cards.png)
![Windows 版：订阅页、看一封信、深色的邮件页](docs/windows.png)

- **订阅**：扣款、试用到期、域名和证书到期前几天提醒。支持季付和自定义周期、常见货币、自定义分组。自己先付了的，点一下“已付”，这期就不再提醒。
- **从账单截图自动填**：把截图粘贴进 Mio，或者在账单页按 ⌃⌥S 再点一下那个窗口（Windows 上点“截图”，或自己设一个快捷键），名称、金额、货币、周期和扣款日就填好了，看一眼再点“添加”。拿不准的留空。全部在本机识别，不上传，也不用给“屏幕录制”权限。
- **银行卡**：常用的几张存一次，加订阅时点一下就选好；从截图里也能认出是哪张。只存种类、末四位和分组，不存完整卡号。管理窗口里能看到每张卡在付哪些订阅、未来 30 天要扣多少。
- **邮件**：Gmail 来了新邮件马上弹出，默认只看主要分类。点一下马上在面板里看到正文。点开信只连 Gmail，发信人没法知道你看过；想看图，点一下“显示图片”。认得出来的追踪小图，怎么点都不取。看着“自动续费失败”的信，付完钱就能在下面点“已付”。
- **退订和删除分开**：退订的留着记录，随时能恢复；删除才是真的没了。两个都会先问你。
- **小猫**：用它的样子告诉你现在有没有事，有事醒着，没事睡觉，来了信就叼给你。四种花色，菜单栏图标的花纹跟着换。摸它会往你手边靠，连摸三下会笑。不想看到它，可以在面板里关掉，提醒也可以改用系统通知。
- 内置 244 个常见服务的图标，输入名字自动配上。
- 简体中文、繁體中文、English（US / UK）、日本語。

## 装上它

### Mac

需要 Apple 芯片的 Mac 和 macOS 26 或更新。

1. 到 [Releases](https://github.com/AiHyo/Mio/releases) 下载最新的 `Mio-版本号.dmg`，双击打开，把 Mio 拖到“应用程序”上。
2. 到“应用程序”里打开 Mio。它没有经过苹果公证，macOS 第一次会拦下它。
3. 到 系统设置 → 隐私与安全性，在最下面找到 Mio，点“仍要打开”。以后就能直接打开了。

有新版时，Mio 会在面板里说一声，点“更新”就装好，再自己打开。不想让它检查，在 设置 → 通用 里关掉。0.1.0 还没有这个功能，要照上面再下载一次。

**找不到图标？** 菜单栏图标太多时，macOS 会把放不下的藏起来。按住 ⌘ 把别的图标拖走，或者再打开一次 Mio，面板会直接出来。也可以在 设置 → 通用 里设一个快捷键。

### Windows

需要 64 位的 Windows 11。

1. 到 [Releases](https://github.com/AiHyo/Mio/releases) 下载最新的 `Mio-版本号-Windows.exe`，双击。
2. 它没有买签名证书，Windows 第一次会拦下它：点“更多信息”，再点“仍要运行”。有时会先扫描十来秒。
3. 点“安装”。它装在你自己的文件夹里，不需要管理员密码，装好会自己打开。

小猫默认收在任务栏右边的小箭头 ^ 里，拖出来就一直看得见。有新版时和 Mac 版一样，点“更新”就行。

和 Mac 版不一样的地方：认账单截图用的是 Windows 自带的文字识别，比 Mac 的弱一些，填好以后多看一眼；Gmail 的密码存在“凭据管理器”里。

### 自己构建

不放心现成的，可以自己构建。下面是 Mac 版的做法，Windows 版的见[最后](#windows-版)。

还需要苹果的命令行工具（`xcode-select --install`），不用装 Xcode。

```sh
scripts/build.sh          # 约半分钟，成品在 build/Mio.app
open build/Mio.app
```

更新时重新构建，再运行 `open -n build/Mio.app`，正开着的旧版会自己存好退出。不加 `-n` 只会唤起旧的那份。自己构建的也会检查新版，点了“更新”就换成 Releases 里的那份。

想长期用，就把 `build/Mio.app` 拖进“应用程序”，再到 设置 → 通用 打开“登录时打开”。

## 连接 Gmail

1. 打开 [两步验证](https://myaccount.google.com/signinoptions/two-step-verification)，已经开了就跳过。
2. 到 [应用专用密码](https://myaccount.google.com/apppasswords) 生成一个 16 位密码。
3. 在 Mio 的 设置 → 邮箱 里填 Gmail 邮箱和这个密码。

第 2 步写着“您的账号不支持您正在尝试的设置”时，多半是两步验证还没开。公司或学校的账号、只用安全密钥做两步验证的、加入了“高级保护”的，[Google 不提供应用专用密码](https://support.google.com/accounts/answer/185833)。

密码只存在本机的钥匙串里（Windows 上是“凭据管理器”），只发给 `imap.gmail.com`。除此之外，只有你点了“显示图片”，或者自己打开了“自动显示图片”，才会去图片所在的网站取图；可能认得出你的，要点“照样显示”才取。还有每天最多一次到 GitHub 看有没有新版，可以关掉。修改 Google 密码后，应用专用密码会失效，要重新生成。

在 Mac 上重新构建之后，macOS 会问能不能读取钥匙串里的这个密码。Mio 会先说明，等你点了“继续”才让系统来问；输入这台 Mac 的登录密码，再点“始终允许”。

不想每次更新都被问，就先运行一次 `scripts/identity.sh`，再构建。它会做一张只在这台 Mac 上用的签名证书，放在 `~/Library/Application Support/Mio Signing/`，不动“登录”钥匙串，也不改系统的信任设置。之后的 `scripts/build.sh` 自动用它签名，并带上一个替 Mio 保管密码的小程序。小程序不随更新变化，所以 macOS 再问一次就不会再问。那个文件夹不要给别人：拿到它，就能签出冒充 Mio 的程序。

## 占用

Mio 很少打开，但一直开着，所以占用有上限，超了就不算做完。

| | 上限 | 实测（M6 Mac mini） |
|---|---|---|
| 空闲时的处理器 | 0.01 % | 0.000 % |
| 空闲时被叫醒 | 每秒 0.2 次 | 每分钟两三次 |
| 内存 | 刚启动 14 MB，用过之后 25 MB | 10～12 MB，18～25 MB |
| 点开面板 | 第一次 200 毫秒，之后 100 毫秒 | 约 100 毫秒，50～65 毫秒 |
| 看一张账单截图 | 1.5 秒 | 0.6 秒 |
| 安装大小 | 6 MB | 5.7 MB |

Windows 版在虚拟机里量的：空闲时 3～5 MB，不用处理器；点开面板 15～30 毫秒；安装大小 3.7 MB。

平时没有任何定时检查：下一次提醒只挂一个定时器，新邮件由 Google 通知，有没有新版只在换了一天、唤醒电脑或打开面板时顺便看。面板关掉就整个拆除，内存马上还给系统。

## 数据

都在本机的 `~/Library/Application Support/Mio/`，Windows 上是 `%APPDATA%\Mio`。`mio.json` 是订阅、银行卡和设置，`Backups` 里是最近 7 份备份，`mail.json` 是最近邮件的发件人、标题和一行摘要。最近几封的正文和图片只放在内存里，不写进硬盘。不上传，没有统计。

换电脑，或者在 Mac 和 Windows 之间搬：在 设置 → 通用 里导出，再到另一台导入。里面没有邮箱密码。

Windows 上卸载：设置 → 应用 → 安装的应用 → Mio，会问要不要连订阅一起删。Mac 上卸载：退出 Mio，删掉应用和上面这个文件夹，再到“钥匙串访问”里删掉“Mio”。做过签名证书的，把 `Mio Signing` 文件夹也删掉。

## 改代码

```sh
scripts/test.sh           # 文字完整性和规则测试，第一次约二十秒
scripts/key.sh            # 更新之后还读不读得到密码、冒充的要不要得到，约二十秒
scripts/build.sh debug && scripts/rehearse.py   # 真的把应用开起来演一遍，自带假的 Gmail 和通知中心
scripts/measure.py        # 量占用，约两分钟，超出上限就报错；加 --long 30 看连开半小时
scripts/icon.sh           # 重新生成应用图标
scripts/update.py         # 真的更新一遍，再试几种做了手脚的新版，约十秒。先运行 scripts/build.sh check
scripts/dmg.sh            # 把 build/Mio.app 打包成 dmg，写好更新清单，需要 uv
```

- `Sources/MioCore`：规则，没有界面。日期、周期、提醒、金额、账单页怎么看。
- `Sources/MioMail`：和 Gmail 的连接，把一封信变成一段段文字和图。
- `Sources/Mio`：界面、菜单栏、通知。
- `Sources/MioRead`：认截图的小进程，用的是 macOS 自带的文字识别，认完就退出，常驻的 Mio 不变重。
- `Sources/MioPic`：取信里图片的小进程，先把自己关进沙盒再干活，看完那封信就退出。`Sources/MioAsk` 是它和 Mio 之间传的话。
- `Sources/MioUpdate`：检查和安装新版的小进程，做完就退出。
- `Resources/Languages`：各语言的文字，以简体中文为准。

### Windows 版

在 `windows/` 里，用 Rust 写，界面直接画在系统的合成器上，没有网页外壳。规则和 Mac 版一样，拿同一批随机题逐题比对过。

它是在 Mac 上编出来的，还没试过直接在 Windows 上编。先装好 [Rust](https://rustup.rs) 和 [llvm-mingw](https://github.com/mstorsjo/llvm-mingw/releases)，把后者的 `bin` 放进 `PATH`，再到 `windows` 文件夹里运行：

```sh
rustup target add x86_64-pc-windows-gnullvm
cargo build --release -p mio --target x86_64-pc-windows-gnullvm   # 成品是 target/x86_64-pc-windows-gnullvm/release/Mio.exe
```

双击成品会问要不要装。自己构建的点了“更新”，也会换成 Releases 里的那份。

- `windows/core`：规则和收信，不碰界面，在 Mac 上也能测。
- `windows/app`：界面、任务栏图标、通知、截图识别、更新和安装。
- `windows/scripts`：在 Mac 上交叉编译和打包，在虚拟机里把 Mio 真的开起来演一遍。

### 用到的别人的东西

Mac 版的第三方代码只有一处：更新用的 [Sparkle](https://sparkle-project.org)，许可证随应用一起附上。只有更新的小进程带着它，常驻的 Mio 不加载。Windows 版用了微软的 [windows-rs](https://github.com/microsoft/windows-rs) 和 [serde_json](https://github.com/serde-rs/json)，许可证在 [`windows/THIRD-PARTY.txt`](windows/THIRD-PARTY.txt)。服务图标和 Visa、美国运通、JCB、Discover 标志的形状来自 [Simple Icons](https://simpleicons.org)（CC0），万事达和银联的是自己画的。商标归各自的公司所有。

## 许可证

代码用 [MIT 许可证](LICENSE)，可以自由使用、修改和分发，保留版权声明就行。上面提到的商标不在其中。
