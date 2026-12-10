# 虹构 macOS 预览 26

本版为 Apple Silicon（arm64）。Windows / Linux 继续提供独立的桌面预览 18；本次不替换其安装包。

- 更新虹构小狗图标和 macOS 工作区，统一浅色、深色和跟随系统的外观；最近使用记录可批量移除，不删除作品。
- 「新建文件」直接选择 RGB / CMYK，文件标签也显示当前模式。
- 直接选择、增减锚点和编组选择集中在同一工具组；平滑工具支持选区预览、精确输入、取消和单步撤销。
- 图像描摹增加 0–100% 平滑设置。相邻多色区共用拟合边界，尽量保留轮廓和交接点；0% 保持原有行为。
- 大型路径运算增加工作量保护，超出预算时保留原图形。高复杂度图稿建议先用副本测试。

## 截图

以下截图在 macOS 上从正式安装的预览 26 原生窗口直接截取，保留实际标题栏、控件和窗口圆角，不加外框。

[启动页](images/kaleiform-home.png) · [深色工作区](images/kaleiform-interface.png) · [浅色工作区](images/kaleiform-interface-light.png) · [新建文件](images/kaleiform-new-document.png)

## 安装与隐私

下载 macOS arm64 DMG 并核对同页 SHA-256；见[安装指南](installation.md)。本版仅有 ad-hoc 签名，未经过 Apple 公证。不需要关闭系统级安全检查。

发布素材为审查后的源码快照及项目已公开的演示图稿截图，不包含维护者的个人文件、恢复数据或本机配置。见[隐私说明](privacy.md)。
