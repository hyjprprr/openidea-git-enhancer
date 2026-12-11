# OpenIDEA Git Enhancer

独立 OpenIDEA 插件（WASM/Rust），只做官方插件没有的两个特性：

1. **项目树分支名**：每个 Git 模块（仓库根）名称后显示 `⎇ <branch>`，悬停显示仓库路径、完整分支和 commit。
2. **光标行 inline blame**：光标停在某行时，行尾显示该行最后编辑人、日期和提交摘要；悬停显示完整信息。

> 顶部分支 widget 显示当前文件所属仓库分支的特性已移除——官方插件已实现。

## 构建与安装

```powershell
cargo +stable-x86_64-pc-windows-gnu build --release --target wasm32-wasip2
# 将 target/wasm32-wasip2/release/openidea_git_enhancer.wasm 复制为 dist/plugin.wasm
```

本机构建遇到 MSVC 链接器缺失，使用 GNU 工具链，且**只给宿主机构建脚本指定链接器**——不要用 `RUSTFLAGS=-C linker=...`，否则会覆盖 wasm 目标链接器，产出普通 module 而非 component：

```powershell
$env:CARGO_NET_GIT_FETCH_WITH_CLI = "true"
$env:CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER = "C:/Users/haopeng.sun/.rustup/toolchains/stable-x86_64-pc-windows-gnu/lib/rustlib/x86_64-pc-windows-gnu/bin/rust-lld.exe"
cargo +stable-x86_64-pc-windows-gnu test
cargo +stable-x86_64-pc-windows-gnu build --release --target wasm32-wasip2
```

校验产物是 component：`od -An -tx1 -N8 dist/plugin.wasm` 应以 `00 61 73 6d 0d 00 01 00` 开头。

安装：把 `plugin.toml`、`icon.svg`、`dist/plugin.wasm` 放到
`%APPDATA%\ai.l0ng.openidea\plugins\hyjprprr.openidea-git-enhancer\0.1.1\`，然后 Reload/重启 IDE，信任项目并批准 `project.read`、`vcs.read`、`events`、`editor.read`、`process:git` 权限。

`process:git` 是必要的：IDE 的 `vcs.blame` 只认项目根仓库，在"根目录非仓库、模块各是仓库"的工作区里永远返回空，所以行内 blame 改为在文件所属模块仓库里执行 `git blame --contents - --line-porcelain -L N,N`，并把编辑器当前缓冲区文本通过 stdin 传给 git——这样即使文件有未保存的插入/删除，光标所在行也能对应到正确的提交和作者，而不是磁盘上同一行号的内容。

## 兼容性

针对 OpenIDEA v0.1.59（插件 API 1.22）构建；用到 `vcs_repository_at`（API 1.16）、`caret-moved`（1.15）、`set_markdown_decorations`（1.16），不兼容 0.1.51 及更早版本。

## 发布到插件商店

社区插件通过 [l0ng-ai/openidea-plugins](https://github.com/l0ng-ai/openidea-plugins) registry 发布：

1. 把本目录推到公开 GitHub 仓库 `hyjprprr/openidea-git-enhancer`（已带 MIT `LICENSE` 和 `.github/workflows/release.yml`）。
2. 本地生成签名密钥（私钥不要提交）：
   ```sh
   openidea-plugin keygen hyjprprr.key
   ```
   记下输出的 public key，填入 `publishing/publishers/hyjprprr.toml` 的 `keys`。
3. 在 GitHub 仓库 Settings › Secrets and variables › Actions 新增 secret `OPENIDEA_PUBLISHER_KEY`，值为私钥文件内容（keygen 生成的文件原文）。
4. 打 tag 并推送：`git tag v0.1.0 && git push origin v0.1.0`。workflow 会在 Linux 上构建、`check`、签名打包，并创建带 `.oiplugin` 附件的 Release；日志最后会打印 `package` URL 和 `sha256`。
5. 把值填进 `publishing/plugins/hyjprprr.openidea-git-enhancer.toml`，再把 `publishing/publishers/hyjprprr.toml` 和该文件按对应路径复制到 registry 仓库，提 PR。维护者审核后约 1 小时内同步到 IDE 的 Available 列表。
6. 后续版本：打新 tag，workflow 自动发 Release；在 registry 的 plugin toml 里追加一个 `[[versions]]`，保留旧版本。

本地 Windows 无法安装 CLI（缺 `dlltool.exe`），所以 build/check/pack 交给 Linux CI；源码里 `publishing/` 只是给registry PR 用的模板，不需要进 marketplace 包。
