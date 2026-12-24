# Mio

住在 macOS 菜单栏里的一只猫。订阅快扣款时提醒你，Gmail 来了新邮件告诉你，其余时间睡觉。

![面板：浅色的订阅页和深色的邮件页](docs/panel.png)
![猫送来的扣款提醒和新邮件通知](docs/card.png)

- **订阅**：扣款、试用到期、域名和证书到期前几天提醒。支持季付和自定义周期、常见货币、自定义分组。
- **邮件**：Gmail 来了新邮件马上弹出，默认只看主要分类，不打开网页也能标为已读。
- **退订和删除分开**：退订的留着记录，随时能恢复；删除才是真的没了。两个都会先问你。
- 内置 244 个常见服务的图标，输入名字自动配上。
- 简体中文、繁體中文、English（US / UK）、日本語。

## 装上它

需要 macOS 26 或更新，以及苹果的命令行工具（`xcode-select --install`），不用装 Xcode。

```sh
scripts/build.sh          # 约半分钟，成品在 build/Mio.app
open build/Mio.app
```

更新时重新构建，再运行 `open -n build/Mio.app`，正开着的旧版会自己存好退出。不加 `-n` 只会唤起旧的那份。

想长期用，就把 `build/Mio.app` 拖进“应用程序”，再到 设置 → 通用 打开“登录时打开”。

**找不到猫？** 菜单栏图标太多时，macOS 会把放不下的藏起来。按住 ⌘ 把别的图标拖走，或者再打开一次 Mio，面板会直接出来。也可以在 设置 → 通用 里设一个快捷键。

## 连接 Gmail

1. 打开 [两步验证](https://myaccount.google.com/signinoptions/two-step-verification)，已经开了就跳过。
2. 到 [应用专用密码](https://myaccount.google.com/apppasswords) 生成一个 16 位密码。
3. 在 Mio 的 设置 → 邮箱 里填地址和这个密码。

第 2 步写着“您的账号不支持您正在尝试的设置”时，多半是两步验证还没开。公司或学校的账号、只用安全密钥做两步验证的、加入了“高级保护”的，[Google 不提供应用专用密码](https://support.google.com/accounts/answer/185833)。

密码只存在本机的钥匙串里，Mio 只连 `imap.gmail.com`。修改 Google 密码后，应用专用密码会失效，要重新生成。

重新构建之后，macOS 可能会问能不能读取钥匙串里的这个密码，点“始终允许”。

## 占用

Mio 很少打开，但一直开着，所以占用有上限，超了就不算做完。

| | 上限 | 实测（M6 Mac mini） |
|---|---|---|
| 空闲时的处理器 | 0.01 % | 0.000 % |
| 空闲时被叫醒 | 每秒 0.2 次 | 每分钟两三次 |
| 内存 | 刚启动 20 MB，用过之后 40 MB | 14～17 MB，35～38 MB |
| 点开面板 | 第一次 200 毫秒，之后 100 毫秒 | 约 100 毫秒，50 毫秒 |
| 安装大小 | 5 MB | 3.3 MB |

平时没有任何定时检查：下一次提醒只挂一个定时器，新邮件由 Google 通知。面板关掉就整个拆除，内存马上还给系统。

## 数据

都在本机的 `~/Library/Application Support/Mio/`。`mio.json` 是订阅和设置，`Backups` 里是最近 7 份备份，`mail.json` 是最近邮件的发件人、标题和一行摘要。不上传，没有统计。

卸载：退出 Mio，删掉应用和上面这个文件夹，再到“钥匙串访问”里删掉“Mio”。

## 改代码

```sh
scripts/test.sh           # 文字完整性和规则测试，第一次约二十秒
scripts/build.sh debug && scripts/rehearse.py   # 真的把应用开起来演一遍，自带假的 Gmail 和通知中心
scripts/measure.py        # 量占用，约一分钟，超出上限就报错；加 --long 30 看连开半小时
scripts/icon.sh           # 重新生成应用图标
```

- `Sources/MioCore`：规则，没有界面。日期、周期、提醒、金额、邮件协议。
- `Sources/Mio`：界面、菜单栏、通知。
- `Resources/Languages`：各语言的文字，以简体中文为准。

没有用任何第三方代码。服务图标的形状来自 [Simple Icons](https://simpleicons.org)（CC0），商标归各自的公司所有。
