# 发版与更新签名说明

本文档记录 PhrasePerch 的版本发布流程，以及自动更新（updater）签名清单的闭环条件。

## 版本号一致性

发版前确认三处版本号一致：

- `package.json` 的 `version`
- `src-tauri/Cargo.toml` 的 `version`
- `src-tauri/tauri.conf.json` 的 `version`

## 构建产物

`npm run tauri:build` 在 Windows 下产出：

- `PhrasePerch_<版本>_x64-setup.exe`：NSIS 安装包
- `PhrasePerch_<版本>_x64-portable.exe`：免安装便携版

## 自动更新（updater）闭环

### 配置现状

- updater 插件已在后端注册；公钥与检查端点已写入 `src-tauri/tauri.conf.json` 的 `plugins.updater`。
- 检查端点：`https://github.com/wj5666619/phraseperch/releases/latest/download/latest.json`
- 后端命令 `get_update_status` 通过 updater 插件拉取清单并比对版本。

### 前置条件：签名私钥 Secret

安装包的 `.sig` 签名与 `latest.json` 清单由 GitHub Actions 在构建时生成，依赖仓库 Secret 中保存与公钥配对的 **minisign 私钥**：

| Secret | 说明 |
| --- | --- |
| `TAURI_SIGNING_PRIVATE_KEY` | 与 `tauri.conf.json` 公钥配对的私钥内容 |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | 私钥口令；未设口令可留空 |

> 该私钥已作为仓库 Secret `TAURI_SIGNING_PRIVATE_KEY` 配置（无口令，`TAURI_SIGNING_PRIVATE_KEY_PASSWORD` 留空）；CI 打标签发版时自动生成 `.sig` 与 `latest.json`。本地手工补发签名时，用 `tauri signer sign --app-version <版本> --private-key <私钥>` 对安装包签名，再按上文结构生成 `latest.json` 并填入 `signature`。

### CI 产物

工作流 `.github/workflows/build.yml` 使用 `tauri-action`：

- `uploadUpdaterJson: true`：生成并上传 `latest.json`
- `uploadUpdaterSignatures: true`：上传安装包对应的 `.sig`
- `updaterJsonPreferNsis: true`：清单优先选用 NSIS 安装包

`latest.json` 结构（Tauri updater 标准格式）：

```json
{
  "version": "0.1.36",
  "notes": "版本说明",
  "pub_date": "2026-12-13T00:00:00Z",
  "platforms": {
    "windows-x86_64": {
      "signature": "<minisign 签名>",
      "url": "https://github.com/wj5666619/phraseperch/releases/latest/download/PhrasePerch_0.1.36_x64-setup.exe"
    }
  }
}
```

### beta（测试）渠道

- 渠道清单：`beta.json`，挂在常驻 `beta` tag Release：
  `https://github.com/wj5666619/phraseperch/releases/download/beta/beta.json`，与 stable 的 `latest` Release 分离，避免渠道资产混挂。
- 后端 `channel_endpoints` 按渠道分流：stable → `/releases/latest/download/latest.json`；beta → `/releases/download/beta/beta.json`；两条渠道均追加 `https://gh-proxy.org/` 前缀作为下载回退源。
- 暂无真实 beta 安装包时，占位 `beta.json` 的 `version` 与当前 stable 持平、`platforms: {}`：Tauri updater 在远端版本不高于当前版本时直接返回「无更新」，不会因缺平台条目抛 `TargetNotFound`。

```json
{
  "version": "0.1.58",
  "notes": "beta 渠道占位清单；当前无可用测试包。",
  "pub_date": "2026-12-16T00:00:00Z",
  "platforms": {}
}
```

- 发布 beta 包：把 `beta` tag 移到对应 beta commit，在该常驻 Release 上传 beta 安装包、便携版与 `.sig`；再用**高于当前 stable** 的 beta 版本号生成 `beta.json`，`platforms.windows-x86_64` 填入安装包 `url` 与 `signature`。

### 私钥丢失与重新生成

若配对私钥丢失，需重新生成密钥对并替换公钥：

1. 用 Tauri CLI 生成新密钥对：`tauri signer generate`
2. 把新公钥回填到 `tauri.conf.json` 的 `plugins.updater.pubkey`
3. 新私钥存入仓库 Secret `TAURI_SIGNING_PRIVATE_KEY`

注意：更换密钥对后，旧版本安装包无法被新签名校验通过；这是密钥轮换的正常代价。

## 发布步骤

1. 三处版本号对齐，提交并合入 `main`。
2. 推送 `v<版本>` 标签（或由 CI 触发），Actions 构建产物并创建草稿 Release。
3. 在 Release 页面核对安装包、便携版、`.sig` 与 `latest.json` 后正式发布。
4. 客户端「设置 → 关于 / 更新检查」会按清单拉取最新版本并校验签名。
