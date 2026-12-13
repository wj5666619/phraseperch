# 贡献指南

感谢你愿意参与纳言 PhrasePerch 的改进！本文档说明开发环境搭建、提交流程与协作约定。

## 开发环境前置

- **操作系统**：Windows 10 / 11（当前仅构建 Windows 产物）
- **Node.js**：22 LTS
- **Rust**：stable 工具链（含 `cargo`）
- **WebView2**：Windows 11 通常已内置；Windows 10 需安装 [WebView2 Runtime](https://developer.microsoft.com/zh-cn/microsoft-edge/webview2/)

## 本地构建

```bash
# 安装前端依赖
npm install

# 开发模式（前端 dev server + Rust 后端，热更新）
npm run tauri:dev

# 生产打包（产出 NSIS 安装包与免安装便携 exe）
npm run tauri:build
```

产物位于 `src-tauri/target/release/bundle/`。

## 代码结构

- `src/`：前端（React 19 + TypeScript + Vite）
  - `features/`：header / list / detail / tags / sticker / settings / drawer 等界面模块
  - `shared/`：类型、IPC 封装、数据 Hook、通用工具与组件
  - `styles/`：设计令牌与组件样式
- `src-tauri/src/`：Rust 后端（数据模型、SQLite、采集、原生剪贴板、命令、设置等）

## 提交与分支约定

- 主分支为 `main`，所有改动经 Pull Request 合入。
- 提交信息建议使用清晰的祈使句，例如 `fix: 修复未开去重时条目重复入库`。
- 一个 PR 聚焦一件事，避免把无关改动混入同一提交。
- 界面 / 交互改动请在 PR 中附上截图或录屏。

## 实现声明

本项目为独立实现，对照同类产品的功能与体验自行设计，**不复制任何参照项目的源码**。贡献代码时请一并遵守这一原则。

## Issue 与评审

- Bug 报告与功能请求使用仓库内的 Issue 模板，便于归类。
- 提交 PR 前请完成自测清单：开发可启动、打包通过、真机验证相关功能、无新增控制台报错。
- 维护者会在评审中给出修改意见，通过后合入 `main`。

## 行为准则

请保持友善、就事论事；人身攻击、骚扰或无关广告不予接受。
