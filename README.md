# 纳言 PhrasePerch

Windows 剪贴板管理器 · 基于 Tauri 2 + React + Rust

![Build](https://github.com/wj5666619/phraseperch/actions/workflows/build.yml/badge.svg)
![License: GPL-3.0](https://img.shields.io/badge/License-GPL--3.0-blue.svg)
[![Website](https://img.shields.io/badge/Website-在线预览-5b8cff)](https://wj5666619.github.io/phraseperch/)

> 收集每一段复制，收纳字句与片段。

![纳言 PhrasePerch 主界面](website/assets/screenshot-main.png)

## 功能

- **历史记录**：自动采集文本、链接、图片、文件列表与 HTML 快照，本地 SQLite 持久化
- **置顶 / 收藏**：常用条目置顶、星标收藏
- **全局搜索**：按内容、来源应用、标签与日期范围检索
- **类型过滤**：文本 / 链接 / 图片 / 文件 / 代码 / 视频 快速筛选
- **彩色标签**：多标签组织，哈希自动配色，支持手工覆盖、新建与全局重命名
- **隐私脱敏**：预览自动隐藏手机号、邮箱、身份证号；敏感标签条目详情默认隐藏，可手动揭示
- **图片 / 视频缩略图**：列表加载压缩缩略图，视频条目自动抽取首帧封面，删除时回收缓存
- **详情侧栏**：完整内容、标签编辑、备注、文件路径清单
- **顺序粘贴队列**：多条记录按序逐条粘贴
- **全局热键**：可配置唤起 / 纯文本 / 队列 / 搜索热键，支持录制与冲突检测
- **原生拖拽**：条目可直接拖出窗口到资源管理器或聊天应用，文件 / 文本 / 富文本随行
- **贴图钉桌面**：图片条目钉为桌面贴纸，可缩放、置顶、复制与另存，集中管理
- **条目工具**：手动新增记录、批量另存所选条目、右键在资源管理器定位文件
- **局域网互传**：同网设备条目直传、配对令牌鉴权与二维码分享，图片文件随行同步
- **系统行为**：开机自启（含提权任务计划）、托盘显隐、窗口边缘停靠、按应用忽略名单
- **外部打开**：用系统默认应用打开条目，外部编辑器保存后自动回写
- **外观定制**：多套皮肤、明暗主题、自定义背景图、紧凑模式与字号档位；本地 ZIP/JSON 主题包导入
- **本地加密**：条目内容 AES-256-GCM 加密，历史可批量迁移，密文检索与去重已适配
- **隐私与性能**：提示音反馈、列表虚拟滚动、历史保留天数自动清理
- **多语言**：内置中 / 英文，设置面板标签与相对时间随语言切换
- **系统通知**：队列就绪等事件推送系统通知
- **历史导入**：只读导入 Ditto（Windows）/ Maccy（macOS）SQLite 历史库，自动去重

## 默认快捷键

| 快捷键 | 作用 |
| --- | --- |
| `Alt + Space` | 唤起 / 隐藏主窗口 |
| `Alt + S` | 顺序粘贴（队列逐条粘贴） |
| `Alt + V` | 纯文本粘贴 |
| `Alt + F` | 聚焦搜索框 |

所有热键均可在设置面板自定义；绑定冲突时会提示已被占用。

## 技术栈

| 层 | 技术 |
| --- | --- |
| 桌面框架 | Tauri 2 |
| 前端 | React 19 + TypeScript + Vite |
| 后端 | Rust + rusqlite + arboard + windows-sys |
| 图标 | lucide-react |

## 目录结构

```
phraseperch/
├── src/                      # 前端
│   ├── features/             # header / list / detail / tags / sticker / settings / drawer
│   ├── shared/               # 类型、IPC 封装、数据 Hook、工具与通用组件
│   └── styles/               # 设计令牌与组件样式
└── src-tauri/                # Rust 后端
    ├── src/
    │   ├── models.rs         # 数据模型与设置
    │   ├── db.rs             # SQLite 建表、迁移与 CRUD
    │   ├── collector.rs      # 剪贴板轮询采集
    │   ├── win_clipboard.rs  # 原生文件列表 / HTML 快照读取
    │   ├── commands.rs        # Tauri IPC 命令
    │   ├── classify.rs        # 类型识别与敏感信息脱敏
    │   ├── process.rs         # 前台进程名与路径
    │   ├── external.rs        # 外部编辑器临时文件监听
    │   ├── settings.rs        # 设置持久化
    │   ├── tray.rs / hotkey.rs / autostart.rs
    │   └── lib.rs / main.rs
    └── tauri.conf.json
```

## 开发

前置：Rust 工具链、Node.js 18+、Windows 下需 WebView2 运行时。

```bash
npm install
npm run tauri:dev      # 启动开发模式（前端 dev server + Rust 后端）
```

## 构建

```bash
npm run tauri:build    # 产出 NSIS 安装包与免安装便携 exe
```

发布产物见 [Releases](https://github.com/wj5666619/phraseperch/releases)：`PhrasePerch_<版本>_x64-setup.exe` 为安装包，`PhrasePerch_<版本>_x64-portable.exe` 为免安装便携版。

## 路线图

- [x] 原生写回文件列表到剪贴板（CF_HDROP）
- [x] 来源应用原生图标提取
- [x] 系统通知；外部条目由系统默认应用打开
- [x] 多语言（中 / 英文，设置面板标签与相对时间已本地化）
- [x] Ditto / Maccy 历史只读导入（Ditto SQLite 完整解析；Maccy 容错读取，正文取标题预览）
- [x] 贴图钉桌面、集中管理面板、窗口尺寸居中缩放（双击空白关闭、复制勾选态、缩放位置屏幕内约束）
- [x] 设置面板侧边分组导航（基础 / 剪贴板 / 同步与传输 / 数据与安全）；主窗口工具栏支持窗口置顶切换、清空历史（保留置顶）、标签管理入口与隐藏窗口
- [x] 局域网跨设备互传（条目设备标记、局域网分片直传、配对令牌鉴权、空闲无设备自动关闭、收到自动复制/打开；图片二进制随行同步 images/ 指纹命名去重、本地缺失回补落盘；文件/视频本体随行 files/ 指纹命名去重（单文件 ≤20MB、单次快照随传 ≤50 个且累计 ≤200MB，超限仅保留路径），跨端缺失时回补落盘为本地副本、可主动从对端拉取；启动清扫 files/ 无引用孤儿副本与残留临时文件；跨端文件/视频条目对端缺失路径降级为缺失态，保留文件名与来源设备）
- [x] 本地条目备份包：全部条目与图片原图导出为 JSON 备份文件，跨设备选文件导入合并去重，不依赖任何云服务器
- [x] 局域网配对二维码分享（主机与令牌扫码导入）
- [x] 更新渠道与启动检查（stable / beta、自动检查开关，updater 插件与公钥已配置）；Release 最新清单 `latest.json` 托管与 minisign 签名校验闭环已通；清单与安装包在 GitHub 直连与国内加速镜像间自动回退，第三方镜像仅做传输加速、不改变信任根（流程见 [RELEASING.md](RELEASING.md)）
- [x] 条目内容本地加密（AES-256-GCM，历史条目可批量迁移；密文检索 / 去重已适配）
- [x] 本地主题包导入（ZIP / JSON 兼容，解压落盘并注入样式）
- [ ] 条目内容端到端加密（公钥体系、跨端密文同步）、在线主题商店市场、扫码回写配置

## 许可

本项目以 **GPL-3.0** 协议开源，详见根目录 [LICENSE](LICENSE)。

Copyright (C) 2026 wj5666619

本项目为独立实现，未复制任何参照项目的源码。
