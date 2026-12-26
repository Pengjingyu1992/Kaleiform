<p align="center"><img src="assets/app-icon/kaleiform-macos-1024.png" width="144" height="144" alt="虹构 Kaleiform Logo"></p>

<h1 align="center">虹构 · Kaleiform</h1>

<p align="center">面向中文创作的免费开源矢量绘图应用</p>

<p align="center">
  <a href="https://github.com/Pengjingyu1992/Kaleiform/releases">下载安装</a> ·
  <a href="docs/installation.md">安装指南</a> ·
  <a href="docs/differences.md">与 VectorCraft 的区别</a> ·
  <a href="ACKNOWLEDGEMENTS.md">致谢</a> ·
  <a href="NOTICE">许可证与署名</a>
</p>

虹构是一款基于 [VectorCraft](https://github.com/storytold/vectorcraft) 的独立衍生项目，
重点打磨中文界面、中文字体与排版体验、紧凑屏幕布局及图片描摹后的交互稳定性。
它不是从零编写的全新绘图引擎，也不是 VectorCraft / ArtCraft 的官方发行版。
上游代码、作者和第三方资产的版权及许可声明均予以保留。

**当前已公开的 macOS 预览版为 [`0.7.0-kaleiform.26`](https://github.com/Pengjingyu1992/Kaleiform/releases/tag/v0.7.0-kaleiform.26)；Windows/Linux 提供[独立桌面预览 26](https://github.com/Pengjingyu1992/Kaleiform/releases/tag/desktop-v0.7.0-kaleiform.26)。** 适合体验、学习与参与开发；重要作品请保留原件并经常另存。
预览 26 更新图标、深浅色工作区、直接选择和平滑工具，增强了多色图像描摹，并在新建文件和文件标签中直接显示 RGB / CMYK。见[预览 26 发布说明](docs/release-preview26.md)。

预览 19 面向 Apple Silicon。修正 EPS/PDF 裁剪和 DXF 布局字段，减少密集路径拖动的准备时间，并为密集原生文档使用紧凑存储。见[预览 19 发布说明](docs/release-preview19.md)。
预览 12 在预览 11 的后台描摹、首帧渲染、界面轻量化和大选区响应优化基础上，增加密集图稿拖动缓存：高保真图像描摹和大量路径移动时，拖动期间使用有界透明预览，松手后一次性精确提交矢量变换。见 [复杂图案拖动说明](docs/dense-drag.md)、[性能第三轮](docs/performance-round3.md)、[界面质感第二轮](docs/polish-round2.md) 和 [稳定性第一轮](docs/stability-round1.md)。
预览 15 发布新的 macOS 工作区与布局改进，并修正性能诊断快捷键在非 macOS 平台与文档设置冲突的问题。恢复副本支持勾选与确认后批量删除，属性面板快速操作增加“释放复合路径”，新建画布详情统一尺寸、出血和高级设置的对齐与间距。见[预览 15 发布说明](docs/release-preview15.md)和[工作区说明](docs/macos-workspace.md)。预览 14 保留为未公开候选，不改写已有标签；已发布安装包的版本以上方 Release 链接为准。
预览 16 发布与叠绘的 PNG 拖拽互通：原图数据保留、透明效果输出、自动嵌入和独立摆放尺寸；普通画布移动越过源窗口边界后转为原生复制拖拽，源图保持原位。见[发布说明](docs/release-preview16.md)、[互通说明](docs/image-interchange.md)和[隐私边界](docs/privacy.md)。
预览 17 源码加入原生 macOS 外观和色彩显示修正（Mac 安装包尚未公开发布）：界面采用 AppKit 语义颜色，窄窗口检查器使用内嵌材质；Metal 显示表面在缩放、重建后保持 sRGB 标记，PNG 与 RGB/灰度 JPEG 的显示解码处理嵌入 ICC。原图字节和 PNG 互通保持不变，不代表新增广色域或 16 位编辑。见[预览 17 发布说明](docs/release-preview17.md)及[色彩说明](docs/native-appearance-color.md)。
本版已同步至官方固定提交 `21355945`，包含官方 `v0.7.0` 之后的改动，
并加入默认动作翻译、浮出面板布局和偏移路径保护。同步范围见 [集成说明](docs/upstream-integration-2026-10-10.md)。
当前提供 **macOS Apple Silicon（M1 / M2 / M3 / M4 等）**、**Windows 10/11 x64** 和 **Linux x86_64** 预览安装包。
Windows 的 MSI/便携 ZIP、Linux 的 DEB/RPM/AppImage/便携包见[独立桌面预览 26](https://github.com/Pengjingyu1992/Kaleiform/releases/tag/desktop-v0.7.0-kaleiform.26)。
Windows 包未配置 Authenticode 签名；Linux 要求 glibc 2.35 以上。安装与验收边界见 [Windows 指南](docs/windows.md)及 [Linux 指南](docs/linux.md)。
源码还保留 Windows ARM64、Linux ARM64、FreeBSD 和 Web 构建入口，
这些平台尚未提供本项目经验证的正式安装包。
不要把“源码有构建支持”理解为“所有平台已完成测试”。

**桌面预览 26**：统一新版小狗图标、最近文件管理、RGB／CMYK 提示和描摹平滑。Windows 与 Linux 已完成安装／功能验收；5 万路径的极端渲染仍可能卡顿，未达到原性能目标。[更新说明](docs/release-desktop-0.7.0-kaleiform.26.md)

**Windows/Linux 工作区更新**：两端现已复用 macOS 预览 17 的紧凑文档标签、画布优先布局、
属性检查器和新建窗口，保留 Windows/Linux 的窗口按钮与完整菜单。
本轮进一步统一 Inter 界面字重、简体中文回退和紧凑布局，见 [UI/字体审查](docs/qa-ui-desktop-2026-10-30.md)。
Windows x64 的 MSI/便携试用构建与安装验证见 [Windows 指南](docs/windows.md)，
Linux 的持续构建见 [Linux packages](https://github.com/Pengjingyu1992/Kaleiform/actions/workflows/linux.yml)。
桌面预览使用独立发布标签和校验清单，保留全部既有 Mac 附件及 latest 标记；[本轮验收与边界](docs/qa-desktop-2026-10-29.md) 单独记录。
后续按钮、命令、文件格式与性能的扩展检查见[桌面功能复查](docs/qa-desktop-2026-10-30.md)。

**预览 5 新增磨砂玻璃界面**：macOS 顶栏和边栏使用原生窗口材质，浮动面板模糊其后方画布；
画板和输入框保持不透明。可在“虹构 → 外观 → 磨砂玻璃”或“首选项 → 用户界面”切换，
关闭后恢复原有实色界面，详见 [界面说明](docs/glass-interface.md)。
同时改进平滑工具图标、笔刷预览和撤销，重排图像描摹面板，补齐中文文案并修复面板遮挡。
全目录基础回归覆盖 90 个工具和 119 项首选项；已通过范围与未实现功能见 [测试报告](docs/qa-2026-10-12.md)。

**预览 6** 加入 macOS 紧凑顶栏：文档使用圆角标签，带新建、关闭和未保存提示，右侧提供适合画板与缩放操作；不再显示居中的应用名。顶栏按钮底色缩小并增加上下留白，点击区域保持不变。“新建画布”只保留一个缩小后的预设窗口，参数可滚动，画板排列等高级选项已合并，创建按钮保持可见，并修正了右侧背景覆盖窗口圆角的问题。首页最近文件改为后台加载的缩略图网格，文件名自动省略，完整路径仅在悬浮提示中显示；预览只在本机内存中缓存。首页不再显示重复的“快速新建文件”预设区，预设统一保留在“新建文件”窗口中。本次验证范围和限制见 [预览 6 测试报告](docs/qa-2026-10-13.md)。



**预览 6 修正版**补上了 macOS“保存 / 另存为”的格式下拉框，可直接选择 AI、EPS、PDF、SVG、
压缩 SVG、DXF、虹构文档或模板；新文件首次保存默认建议 PDF 兼容 AI，已有文件仍按原格式保存。
同时包含仓库已合入的 JPEG 解码修复。保存格式的改动属于虹构应用自身，不修改 macOS 系统设置。

## 最新界面

![虹构中文深色工作区](docs/images/kaleiform-interface.png)

[启动页](docs/images/kaleiform-home.png) · [浅色工作区](docs/images/kaleiform-interface-light.png) · [新建文件与 RGB / CMYK](docs/images/kaleiform-new-document.png)

## 下载与安装

**复制给 Agent：**

```text
请从这个仓库的 Releases 下载适配我电脑系统和架构的已发布版本，安装后用示例素材实际跑通一次：https://github.com/Pengjingyu1992/Kaleiform
```

1. 打开 [Releases](https://github.com/Pengjingyu1992/Kaleiform/releases)，选择最新的虹构预览版。
2. Apple Silicon Mac 下载 `kaleiform-0.7.0-kaleiform.26-macos-arm64.dmg`。
3. 打开 DMG，将 **虹构.app** 拖入 **Applications / 应用程序**，从应用程序文件夹启动。
4. 本版只有 ad-hoc 本地签名，**没有 Apple Developer ID 签名或公证**。如果 macOS 拦截，
   先核对下载来源和 SHA-256，再按系统提示前往“系统设置 → 隐私与安全性 → 仍要打开”。
   不需要关闭系统的全局安全检查。具体步骤及 ZIP 备选见 [安装指南](docs/installation.md)。

Windows 用户从[桌面预览 26](https://github.com/Pengjingyu1992/Kaleiform/releases/tag/desktop-v0.7.0-kaleiform.26) 下载 MSI 或 portable.zip，核对同页 Windows `.sha256` 后安装或解压；便携版运行 `vectorcraft.exe`。

Linux 用户从[同一桌面预览](https://github.com/Pengjingyu1992/Kaleiform/releases/tag/desktop-v0.7.0-kaleiform.26)下载对应格式及 `vectorcraft-0.7.0-kaleiform.26-linux-x86_64.sha256`，
按 [Linux 安装指南](docs/linux.md) 校验后安装。Linux 安装包已通过最小 Ubuntu 运行检查，
Fedora/RPM 安装和真实硬件等验收边界见指南；原 Mac 文件及校验清单继续保留。

中文系统会自动使用中文；也可以在“语言 / Language”菜单或“首选项 → 用户界面 → 语言”选择“简体中文”。
本版不额外打包 craft-fonts 中文字体，中文通过已安装的系统字体回退显示；macOS 通常使用苹方等系统字体。
这些系统字体不包含在我们的下载包中。源码构建可选择嵌入具有再分发许可的 craft-fonts 字体。

## 可以做什么

以下主体能力来自 VectorCraft，我们在此基础上维护中文体验和修复：

- 钢笔、形状、画笔、锚点编辑、路径布尔运算、对齐、图层与画板。
- 填色、描边、渐变、网格、外观、重复、混合和变形等矢量创作功能。
- 文字排版、字体选择，以及上游已有的 CJK 禁则、标点压缩、字间对齐等能力。
- 图片转矢量的图像描摹，包含彩色、灰度、黑白和不同预设。
- SVG / PDF 及 PDF 兼容 `.ai` 的导入导出，以及常见位图输出。
  非 PDF 兼容的专有 `.ai` 内容不保证可读；复杂文件往返也不保证完全无损。
- 预览 6 已补齐 EPS / ASCII DXF 的打开、简单编辑、保存及另存为。
  EPS 保存附带虹构编辑数据；DXF 默认保留可编辑文字和描边，但不保证 CAD 数据无损往返。
  版本边界、覆盖保护及用法见 [EPS / DXF 文件说明](docs/eps-dxf.md)。
- 撤销重做、原生 JSON 文档、命令行批处理、JSON 控制通道及 MCP。

菜单入口存在不等于所有复杂工作流都已达到专业软件的成熟度。
文件兼容、印前色彩、复杂文字与大型文档请先用副本验证。

## 虹构与 VectorCraft 有什么不同

本版的比较基线为 VectorCraft 固定提交
[`21355945`](https://github.com/storytold/vectorcraft/commit/21355945ea2a4d1136da4deed36d07b6aca21c52)。
旧版 `0.4.0-kaleiform.3` 与本版的基线分别记录在 [UPSTREAM.md](UPSTREAM.md)；
下表介绍虹构维护的差异，**不是声称领先最新上游的完整功能比较**。

| 方面 | 上游基础 | 虹构在本版本中的重点 |
|---|---|---|
| 项目品牌 | VectorCraft / ArtCraft | 虹构 · Kaleiform 名称、红色小狗 Logo、平台图标与中文 macOS 应用名称 |
| 中文界面 | 上游已包含简体中文和本地化框架 | 保留并整理中文文案、旧语言设置迁移，修复部分悬浮提示和默认动作未翻译的问题 |
| 中文字体 | 系统 / 可选内嵌字体回退 | 回退时匹配文字字重，区分普通与较粗 UI 字体，改善中西文字体基线一致性 |
| 中文断行 | 已有禁则、Mojikumi 与字间排版 | 补充部分标点禁则，紧急断行保持整形簇边界，避免拆开组合字形 |
| 浮动面板 | 原有面板与停靠系统 | 约束实际可用宽高，增加滚动，防止标题、菜单和关闭按钮挤出面板 |
| 磨砂玻璃外观 | 原有亮度主题 | 可关闭的 macOS 原生窗口材质和有界画布模糊，画板、输入框与导出内容保持不变 |
| 平滑工具 | 原有局部曲线拟合 | 更易识别的图标、屏幕像素笔刷半径、基于快照的预览、Esc 取消与单次拖动单步撤销 |
| 图像描摹面板 | 原有描摹引擎与选项 | 重排常用/高级参数、显式预览与应用流程，未应用参数时阻止误扩展 |
| 拖动取消与撤销 | 原有交互快照 | 修复选择/钢笔拖动取消及切换工具残留状态，增加全工具安全性扫描 |
| 偏移路径保护 | 原有偏移运算 | 增加协作式工作量/超时限制与桌面取消；取消、失败或过期结果不覆盖原图形，不改变几何精度 |
| 新建文档 | 原有预设和参数面板 | 短屏下预设、参数区可滚动，创建按钮保持可见 |
| 密集描摹 | 官方轮廓预算、并行描摹、图像和复杂度上限 | 采用官方显示保护，保留大选择集批量查询优化 |
| 忽略白色 | 原有描摹选项 | 修复叠色描摹时底层颜色重新填满白色孔洞的问题，并加入回归测试 |
| 异常 PDF 导出 | 原有 PDF 导入与导出库 | 拦截超出安全范围的路径坐标，避免已复现的整数溢出退出；被省略的图形会产生警告 |
| 对外链接 | 原有社区 / 品牌入口 | 移除原产品的推广入口；文档与法律声明保留上游来源和致谢 |

详细实现位置、验证边界和仍保留的兼容标识见 [差异说明](docs/differences.md)。

## 从源码运行

需要 Git、Rust **1.95 或更高版本**及操作系统的本地编译工具；macOS 安装 Xcode Command Line Tools。

```sh
git clone https://github.com/Pengjingyu1992/Kaleiform.git
cd Kaleiform
cargo run --release --locked -p vectorcraft
```

兼容性原因，Cargo 包名仍为 `vectorcraft`；实际 macOS App 和界面名称是“虹构”。

```sh
cargo xtask bundle       # macOS: dist/虹构.app
cargo xtask ci           # fmt / clippy / test / assets / brands / layers / wasm
```

运行完整检查前安装 `rustup target add wasm32-unknown-unknown`。
其他平台依赖、CLI、Web 与可选中文字体构建见 [安装指南](docs/installation.md) 和
[开发文档](docs/development.md)。

## 隐私与兼容性

- 普通绘图不需要账号或 API key。本发行版没有加入云同步、遥测或自动上传作品的服务。
- 原项目的本地设置、恢复数据和旧格式兼容机制仍保留。与 VectorCraft 同机使用时，
  旧包标识及设置路径可能共享，**不是完全隔离的双应用配置**。升级前请备份作品与设置。
- MCP / 控制通道默认关闭。连接运行中的应用需使用[配对密钥](docs/control-protocol.md#pairing)。持有密钥的客户端可读写文件及全部文档。
  外接 AI 工具的供应商可能接收数据，这由客户端配置决定，不属于“绝不联网”的保证。
- 发布采用独立清洁快照；没有携带开发机的旧 Git 历史、个人文档、设置、日志或凭据。
  编译产物会去除本机路径，下载包附 SHA-256。检查范围见 [发布隐私说明](docs/privacy.md)。

发现问题请提交 [Issue](https://github.com/Pengjingyu1992/Kaleiform/issues)，不要附带 API key、
私人作品或未经脱敏的日志。安全漏洞请按 [SECURITY.md](SECURITY.md) 私密报告。

## 致谢与许可证

衷心感谢 **VectorCraft 作者 Brandon Thomas、BFlat，以及 ArtCraft 项目团队**
为开源社区贡献绘图引擎、工具、文档、基础设施与持续维护工作。
没有他们与上游社区的贡献，就没有虹构的起点。
也感谢 VectorCraft 的所有贡献者，以及 Rust、egui / eframe、Vello、Lucide 和字体项目社区。
完整说明见 [ACKNOWLEDGEMENTS.md](ACKNOWLEDGEMENTS.md)。

项目代码按 **MIT OR Apache-2.0** 双许可证开源，可任选其一使用；原作者权利和第三方许可不因改名消失。
第三方图标、字体与依赖遵循各自的许可证，见 [LICENSE-MIT](LICENSE-MIT)、
[LICENSE-APACHE](LICENSE-APACHE)、[NOTICE](NOTICE) 与 [ASSETS.md](ASSETS.md)。
虹构与 VectorCraft / ArtCraft 独立维护，不代表他们背书；也与 Adobe 无隶属关系。
