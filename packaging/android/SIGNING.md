# Android 发布签名与升级

## 版本与包名

| 构建入口 | 应用 ID | 用途 |
| --- | --- | --- |
| `bash scripts/build_p2_android.sh apk` | `local.rplayer.prototype` | 本机开发，使用 Rune 本地签名 |
| `bash scripts/package_release.sh android` 或 `packages.yml` | `local.rplayer.android` | 正式版与 Beta 共用长期发布证书 |

2026-12-24 核对 GitHub Release 中的 arm64-v8a APK。v0.2.1 的签名证书 SHA-256 以 `7724c5ed` 开头，v0.2.2 以 `c5c00a72` 开头。两版清单的 `versionCode` 从 4 增至 5，但 Android 仍会拒绝签名不匹配的覆盖安装。新包名允许首次手动安装时保留旧版及其私有数据。两者不能直接互读数据。

## 首次配置

在仓库外保管一个只含一个签名条目的 PKCS#12 密钥库。密钥密码和库密码保持一致。保留独立的加密备份。每次发布都要沿用同一私钥，避免因更换密钥导致现有用户无法更新。参阅 [Android 应用签名](https://developer.android.com/studio/publish/app-signing)。

在 GitHub 仓库的 Settings → Secrets and variables → Actions 中配置以下值。

| 类型 | 名称 | 内容 |
| --- | --- | --- |
| Secret | `RPLAYER_ANDROID_KEYSTORE_BASE64` | 密钥库二进制的单行 Base64 |
| Secret | `RPLAYER_ANDROID_STORE_PASSWORD` | 库密码 |
| Variable | `RPLAYER_ANDROID_CERT_SHA256` | 通过 `keytool -list -v -keystore <密钥库路径>` 查看证书 SHA-256，可带冒号 |

本机打包使用同名环境变量。凭据不可提交到仓库。CI 仅在 `main` 的独立签名步骤注入凭据，临时密钥库在步骤退出时清除。签名失败或证书指纹不匹配会中止构建。两个 ABI 通过检查后才进入 `target/packages` 并生成校验清单。

## 发布与验收

1. 同步根 `Cargo.toml` 和 `AndroidManifest.xml` 中的版本名，并将 `versionCode` 增至所有历史正式版、Beta 之上。CI 使用完整标签历史检查。安装包文件名保留 `-test.apk` 以兼容官网下载链接。
2. 在旧测试包旁安装首个固定签名版本，确认旧应用和数据保留。使用相同签名的更高版本验证覆盖更新，确认登录状态和更新通道保留。
3. 验证设置中检测、下载、取消授权、授权后重试、取消安装、确认安装和安装后版本显示。分别检查 arm64-v8a 与 x86_64。不同签名、错误包名、错误摘要和未递增的版本号均应被拦截。
