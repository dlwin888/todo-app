# Notes 项目踩坑总结

从零搭建到 CI/CD 打通，全程踩过的问题按阶段分类记录。

---

## 一、开发阶段（本地 Windows）

### 环境与工具

| 现象 | 根因 | 修复 |
|---|---|---|
| `docker: command not found` | Windows 没装 Docker | 改用 `postgresql_embedded` 嵌入式数据库 |
| `npm install -g` EPERM | `D:\Program Files\nodejs\` 是系统受保护目录 | 改 npm prefix 到用户目录（或绕开全局装） |
| curl 报 `Bad hostname` + `command not found` | bash 里用了 cmd 的 `^` 续行符 | bash 用 `\`，或写成一行 |
| 中文 JSON 解析失败 | Git Bash 终端默认非 UTF-8 编码 | 用文件 `--data-binary @file` 传；前端 axios 无此问题 |

### Rust 依赖与 API 变化

| 现象 | 根因 | 修复 |
|---|---|---|
| `postgresql_embedded` 无 `runtime-tokio` feature | feature 名是 `tokio` 不是 `runtime-tokio` | 改 `features = ["tokio"]` |
| `argon2` 编译错误 `SaltString` 找不到 | `argon2` 自动解析到 0.6，代码是 0.5.x API | `cargo add argon2@0.5.3` 固定版本 |
| `jsonwebtoken 12` panic `CryptoProvider` | 12.0 默认不带加密后端 | `features = ["rust_crypto"]` |
| `from_secret` 返回 `Result` | 12.0 API 变更 | `map_err(...)?` 先解包 |
| `TestServer::new` 没有 `unwrap` | `axum-test 0.17` 的 `new` 直接返回 `TestServer` | 去掉 `.unwrap()` |

### 数据库

| 现象 | 根因 | 修复 |
|---|---|---|
| `Command error: stdout=; stderr=` 空错误 | 5433 端口被残留 `postgres.exe` 占 | `netstat -ano` 找 PID → `taskkill //PID <pid> //F` |
| `invalid credentials` 突然出现 | `data_dir` 隐式路径漂移，数据库被重置 | 显式固定 `settings.data_dir` 和 `settings.password` |
| `password authentication failed` | 数据目录里是旧密码初始化的 | 删 `data_dir` 重新 init |
| `initdb: cannot be run as root` | PostgreSQL 安全设计 | 换非 root 用户（服务器上是 `www`） |

### 前后端交互

| 现象 | 根因 | 修复 |
|---|---|---|
| `rust-embed` 编译报 `dist does not exist` | 编译期宏扫描 `frontend/dist`，目录不存在 | **先前端 `npm run build`，再后端 `cargo build`** |
| TypeScript `URL.revokeObjectURL` 参数为 `undefined` | `noUncheckedIndexedAccess` 下索引返回 `string \| undefined` | `const url = blobUrls.value[att.id]` 后 `if (url)` 收窄 |
| git add 报 `'backend/' does not have a commit checked out` | 子目录里嵌套了 `.git/`（`cargo new` 或 `npm create vue` 自动创建） | `rm -rf backend/.git frontend/.git` |
| Markdown 渲染空白 | 内容写进了 `title` 而不是 `content` | 前端新建表单加 `content` 输入框 |

---

## 二、部署阶段（宝塔服务器）

### 用户权限

| 现象 | 根因 | 修复 |
|---|---|---|
| `initdb: cannot be run as root` | PostgreSQL 拒绝 root 跑 `initdb`/`postgres` | 用 `su -s /bin/bash www -c "..."` 降权 |
| `initdb: could not access directory pgdata: Permission denied` | `pgdata` 属主是 root 或 notes | `chown -R www:www /www/wwwroot/notes` + `chmod 700 pgdata` |

### 启动管理

| 现象 | 根因 | 修复 |
|---|---|---|
| `./start.sh: line 6: ... Is a directory` | `>>` 重定向指向了目录（`/www/wwwroot/notes/` 而不是 `notes.log`） | 改用 **systemd**，`start.sh` 废弃 |
| 服务日志看不到 | `nohup ... > /dev/null 2>&1` 丢弃了输出 | 改 systemd，`journalctl -u notes` 看 |

### 安全

| 现象 | 根因 | 修复 |
|---|---|---|
| 无法从 `/proc/<pid>/environ` 读 `JWT_SECRET` | 只有进程属主或 root 可读 | **伪造 token 间接验证**：用 `dev-secret-change-me` 签 token → 应被拒（401） |
| `JWT_SECRET` 还是默认值（漏洞） | 启动脚本里的 `export` 没生效 | `/etc/notes-secrets` + systemd `EnvironmentFile`，去掉引号 |

---

## 三、CD 阶段（GitHub Actions）

### Secrets 与认证

| 现象 | 根因 | 修复 |
|---|---|---|
| `error: missing server host` | `SSH_HOST` secret 没配 / 名字大小写错 | Settings → Secrets 检查四个：`SSH_HOST` `SSH_USER` `SSH_KEY` `SSH_PORT` |
| `ssh: handshake failed: unable to authenticate` | `SSH_KEY` 内容错（缺 BEGIN/END、CRLF 换行、私钥不匹配） | 重新粘贴完整私钥；`file ~/.ssh/...` 确认是 OpenSSH private key |

**两对 SSH key 不能混淆**：

| Key | 方向 | 存在哪 |
|---|---|---|
| `github_actions_deploy` | GitHub Actions → 服务器 | 本地生成，私钥填 GitHub Secrets，公钥加服务器 `authorized_keys` |
| `github_deploy` | 服务器 → GitHub | **服务器**生成，公钥加 GitHub Deploy key，私钥留在服务器 `~/.ssh/` |

### 构建顺序

| 现象 | 根因 | 修复 |
|---|---|---|
| CI `cargo test` 报 `rust-embed folder does not exist` | 前端构建在 `cargo test` 之后，`dist/` 不存在 | **前端构建移到最前** |
| `cargo: command not found` | SSH 非交互 shell 不加载 `.bashrc` | `export PATH="$HOME/.cargo/bin:$PATH"`（+ `source ~/.cargo/env`） |

### 脚本陷阱

| 现象 | 根因 | 修复 |
|---|---|---|
| 健康检查循环一次都没跑，日志直接 `Process exited with status 7` | `set -e` + `curl` 连接失败返回非 0 → 立刻终止 | `curl ... \|\| echo "000"` 让命令恒返回 0 |
| 启动失败但看不到原因 | 日志被 `/dev/null` 丢弃 | systemd → `journalctl -u notes -n 40` 失败时打印 |

### 网络

| 现象 | 根因 | 修复 |
|---|---|---|
| `curl 28 Failed to connect to github.com port 443 after 134596 ms` | 国内服务器访问 github.com 超时 | **`ssh://git@ssh.github.com:443`**（SSH over HTTPS 端口） |

**SSH over HTTPS 配置**：

```bash
# 服务器生成 key
ssh-keygen -t ed25519 -C "notes-server-deploy" -f ~/.ssh/github_deploy -N ""
# 公钥加到 GitHub → Settings → Deploy keys

# .ssh/config
Host ssh.github.com
  HostName ssh.github.com
  Port 443
  User git
  IdentityFile ~/.ssh/github_deploy
  IdentitiesOnly yes
  StrictHostKeyChecking accept-new

# 改 origin
cd /opt/todo-app
git remote set-url origin ssh://git@ssh.github.com:443/dlwin888/todo-app.git
```

验证：`ssh -T git@ssh.github.com` 应输出 `Hi dlwin888!`。

---

## 四、最重要的五个问题（按影响排序）

| 排序 | 问题 | 影响 | 为什么重要 |
|---|---|---|---|
| 1 | **`data_dir` 隐式路径漂移** | 数据库被重置、用户数据丢失 | 显式路径 + 固定密码是生产基本要求 |
| 2 | **`JWT_SECRET` 用默认值** | 任何人可伪造 token 冒充任意用户 | 伪造 token 测试是唯一的可靠验证方式 |
| 3 | **`rust-embed` 编译期扫描 `dist/`** | CI/CD 都要求"先前端后后端" | 编译期宏的依赖不能靠运行时"补" |
| 4 | **root 不能跑 PostgreSQL** | 部署第一步就失败 | Linux 上跑 postgres 必须降权 |
| 5 | **服务器访问 GitHub 超时** | CD 卡在拉代码 | 国内环境要用 `ssh.github.com:443` 或云端构建 |

---

## 五、经验教训

1. **"哪个用户跑"是第一问题** — 涉及 PostgreSQL 的部署必须先决定用哪个用户，权限（`chown`、`chmod`）一次配齐。

2. **编译期宏的依赖必须"提前满足"** — `rust-embed`、`sqlx::query_as!`（宏版本）、`include_str!` 都要求编译时文件存在。CI/CD 里的构建顺序要严格按此排列。

3. **`set -e` 是双刃剑** — 它保证"失败就停"但也会让"预期失败的探测命令"终止脚本。curl / grep 这类探测命令后面加 `|| true` 或 `|| echo fallback`。

4. **密钥管理要分层** — `JWT_SECRET` 放 `/etc/notes-secrets`（600 权限）；服务器 SSH key 和 GitHub Actions SSH key 分开；都不进 git 仓库。

5. **`systemd` > `nohup` + `start.sh`** — 开机自启、崩溃重启、journald 日志、环境变量统一管理，一次性解决的启动问题。

6. **网络不通时考虑架构而非修补** — 服务器访问 GitHub 超时，可以换 SSH 443 端口；如果连这个也不通，就该改"云端构建 + SCP 上传"（GitHub Actions 在云端编译，SCP 只传二进制）。

7. **验证靠"行为"不靠"配置"** — 与其纠结 `/proc/<pid>/environ` 能不能读，不如伪造 token 看是否 401。与其纠结 `git remote -v` 输出，不如手动 `git fetch` 看结果。

8. **Windows 与 Unix 工具的差异** — 续行符（`\` vs `^`）、编码（UTF-8 vs GBK）、PATH、文件权限、`su` 需要密码还是免密——每一样都可能成为排查时间黑洞。

---

## 六、当前状态

| 阶段 | 状态 |
|---|---|
| Notes 项目功能（1–5） | ✅ 全部完成 |
| 单二进制打包 | ✅ `rust-embed` + `postgresql_embedded` bundled |
| systemd 部署 | ✅ `/etc/systemd/system/notes.service` |
| CI（GitHub Actions 测试） | ✅ 6 个测试 + clippy |
| CD Secrets 配置 | ✅ 4 个 Secrets |
| CD 服务器 SSH 认证 | ✅ `ssh -T git@ssh.github.com` 成功 |
| CD 首次完整跑通 | ⏳ **待验证** — push 一次触发，看 Actions 绿勾 |

**下一步**：本地随便改点东西 push，观察 Actions 日志是否到 `✓ 服务已就绪 (api/notes → 401)`。绿勾后 CD 打通，后续每次 push 自动部署。