# 自动化发布文档（GitHub Actions CD）

这是 Notes 项目的 CI/CD 说明，供后续维护者或自己参考。

---

## 一、架构概览

```
本地 git push (main 分支)
        │
        ▼
┌──────────────────────────────────────┐
│  GitHub Actions                       │
│  ├─ CI (ci.yml)   测试 + 类型检查      │
│  └─ CD (deploy.yml) SSH → 服务器部署   │
└──────────────────────────────────────┘
        │
        ▼ SSH (appleboy/ssh-action)
┌──────────────────────────────────────┐
│  服务器                                │
│  /opt/todo-app      ← git 仓库 (SRC)  │
│  /www/wwwroot/notes ← 运行时 (RUN)    │
│  /etc/notes-secrets ← 密钥            │
│  systemd: notes.service               │
└──────────────────────────────────────┘
```

**核心原则**：**源码和运行时分离**。`/opt/todo-app` 是纯 git 仓库（构建完就被覆盖），`/www/wwwroot/notes` 只放运行时产物（二进制 + pgdata + 附件），`git reset --hard` 不会碰到数据。

---

## 二、目录与文件布局

### 服务器路径

| 路径 | 用途 | 属主 | 权限 |
|---|---|---|---|
| `/opt/todo-app` | git 仓库，构建源码 | root | 755 |
| `/opt/todo-app/frontend/dist` | 前端产物，`rust-embed` 编译期扫描 | root | 755 |
| `/opt/todo-app/backend/target/release/backend` | 编译出的二进制 | root | 755 |
| `/www/wwwroot/notes/backend` | 运行的二进制 | www | 755 |
| `/www/wwwroot/notes/pgdata` | PostgreSQL 数据 | www | 700 |
| `/www/wwwroot/notes/.theseus` | PG 二进制缓存 + 附件存储 | www | 755 |
| `/etc/notes-secrets` | `JWT_SECRET`、`RUST_LOG` | root | 600 |
| `/etc/systemd/system/notes.service` | systemd 服务定义 | root | 644 |

### 仓库内的 workflows

```
.github/workflows/
├── ci.yml       # push / PR → cargo test + npm run build
└── deploy.yml   # push 到 main → SSH 部署
```

### 关键文件

| 文件 | 位置 | 说明 |
|---|---|---|
| `backend/src/main.rs` | 仓库 | 读 `PORT` 环境变量，默认 3002 |
| `frontend/index.html` | 仓库 | 页面标题、favicon |
| `start.sh` | **仅服务器** | 已废弃（systemd 取代），可删 |

---

## 三、一次性配置（新服务器部署时做）

### 3.1 GitHub Secrets

仓库 → **Settings** → **Secrets and variables** → **Actions** → **New repository secret**：

| Name | Value | 说明 |
|---|---|---|
| `SSH_HOST` | 服务器 IP 或域名 | 避免填 Cloudflare 代理域名 |
| `SSH_USER` | `root` | 需要 sudo 权限执行 systemctl |
| `SSH_KEY` | 私钥完整内容 | 含 `-----BEGIN...` 到 `-----END...` |
| `SSH_PORT` | `22` | 非默认端口时才需配置 |

**SSH key 生成**（本地）：

```bash
ssh-keygen -t ed25519 -C "github-actions-deploy" -f ~/.ssh/github_actions_deploy -N ""
```

公钥（`~/.ssh/github_actions_deploy.pub`）追加到服务器的 `/root/.ssh/authorized_keys`，私钥填入 `SSH_KEY`。

**权限检查**（服务器）：

```bash
chmod 700 /root/.ssh
chmod 600 /root/.ssh/authorized_keys
```

### 3.2 服务器前置

**1. Rust 工具链**（root）：

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh
source ~/.cargo/env
```

cargo 在 `/root/.cargo/bin/`——**deploy.yml 里已经 `export PATH` 处理了**，非交互 SSH 也能找到。

**2. Node 20+**（宝塔默认已装）。

**3. 密钥文件** `/etc/notes-secrets`：

```bash
# 生成随机密钥
openssl rand -base64 32

cat > /etc/notes-secrets << 'EOF'
JWT_SECRET=把上面的随机值粘进来，不要带引号
RUST_LOG=info
EOF

chmod 600 /etc/notes-secrets
```

**4. 运行时目录**：

```bash
mkdir -p /www/wwwroot/notes/pgdata
mkdir -p /www/wwwroot/notes/.theseus
chown -R www:www /www/wwwroot/notes
chmod 700 /www/wwwroot/notes/pgdata
```

**5. 源码仓库**：

```bash
mkdir -p /opt/todo-app
cd /opt/todo-app
git clone https://github.com/dlwin888/todo-app.git .
```

**6. systemd 服务** `/etc/systemd/system/notes.service`：

```ini
[Unit]
Description=Notes web app
After=network.target

[Service]
Type=simple
User=www
Group=www
WorkingDirectory=/www/wwwroot/notes
Environment="PG_DATA_DIR=/www/wwwroot/notes/pgdata"
Environment="PORT=3002"
EnvironmentFile=/etc/notes-secrets
ExecStart=/www/wwwroot/notes/backend
Restart=on-failure
RestartSec=5

[Install]
WantedBy=multi-user.target
```

```bash
systemctl daemon-reload
systemctl enable notes
```

---

## 四、两个 Workflow 文件

### 4.1 `ci.yml`（测试 + 构建）

```yaml
name: CI

on:
  push:
    branches: [main]
  pull_request:
    branches: [main]

jobs:
  test:
    runs-on: ubuntu-latest

    services:
      postgres:
        image: postgres:16
        env:
          POSTGRES_PASSWORD: postgres
          POSTGRES_DB: todo
        ports:
          - 5432:5432
        options: >-
          --health-cmd "pg_isready -U postgres"
          --health-interval 10s
          --health-timeout 5s
          --health-retries 5

    steps:
      - uses: actions/checkout@v4

      # 前端构建必须先跑 —— rust-embed 是编译期宏
      - uses: actions/setup-node@v4
        with:
          node-version: 20
          cache: npm
          cache-dependency-path: frontend/package-lock.json

      - name: frontend build
        working-directory: frontend
        run: |
          npm ci
          npm run build

      - uses: dtolnay/rust-toolchain@stable
        with:
          components: clippy

      - uses: Swatinem/rust-cache@v2
        with:
          workspaces: backend

      - name: cargo test
        working-directory: backend
        env:
          DATABASE_URL: postgres://postgres:postgres@localhost:5432/todo
          JWT_SECRET: ci-test-secret-not-for-prod
        run: cargo test --all-targets

      - name: cargo clippy
        working-directory: backend
        run: cargo clippy --all-targets -- -D warnings
        continue-on-error: true
```

**顺序关键**：`npm run build` 必须在 `cargo test` 之前——`#[derive(RustEmbed)]` 在 `main.rs` 编译期展开，`dist/` 不存在会编译失败。

### 4.2 `deploy.yml`（自动部署）

```yaml
name: Deploy

on:
  push:
    branches: [main]
  workflow_dispatch:            # 允许网页手动触发

jobs:
  deploy:
    runs-on: ubuntu-latest
    needs: []

    steps:
      - name: Deploy via SSH
        uses: appleboy/ssh-action@v1
        with:
          host: ${{ secrets.SSH_HOST }}
          username: ${{ secrets.SSH_USER }}
          key: ${{ secrets.SSH_KEY }}
          port: ${{ secrets.SSH_PORT }}
          script_stop: true
          script: |
            set -e

            [ -f "$HOME/.cargo/env" ] && source "$HOME/.cargo/env"
            export PATH="$HOME/.cargo/bin:/usr/local/bin:/usr/bin:/bin:$PATH"

            SRC=/opt/todo-app
            RUN=/www/wwwroot/notes
            APP_PORT=3002
            BIN=$RUN/backend

            echo "==> 停止服务"
            systemctl stop notes || true
            pkill -f "$BIN" || true
            pkill -u www -f postgres || true
            sleep 2

            echo "==> 拉代码"
            cd $SRC
            git fetch origin main
            git reset --hard origin/main

            echo "==> 前端构建"
            cd $SRC/frontend
            npm ci
            npm run build

            echo "==> 后端构建"
            cd $SRC/backend
            cargo build --release

            echo "==> 替换运行二进制"
            cp $SRC/backend/target/release/backend $BIN.new
            chown www:www $BIN.new
            chmod +x $BIN.new
            mv $BIN.new $BIN

            echo "==> 权限"
            chown -R www:www $RUN/pgdata
            chmod 700 $RUN/pgdata
            chown -R www:www $RUN/.theseus 2>/dev/null || true

            echo "==> 启动（systemd）"
            systemctl daemon-reload
            systemctl start notes

            echo "==> 健康检查"
            for i in $(seq 1 15); do
              code=$(curl -s -o /dev/null -w '%{http_code}' \
                http://127.0.0.1:$APP_PORT/api/notes 2>/dev/null || echo "000")
              if [ "$code" = "401" ]; then
                echo "✓ 服务已就绪 (api/notes → 401)"
                exit 0
              fi
              echo "  等待服务启动 ($i/15)... 状态: $code"
              sleep 2
            done

            echo "!! 启动超时，日志："
            journalctl -u notes -n 40 --no-pager
            systemctl status notes --no-pager
            exit 1
```

**关键设计**：

| 设计点 | 作用 |
|---|---|
| `set -e` + `script_stop: true` | 任一步失败立即终止，不部署半成品 |
| `export PATH` | SSH 非交互 shell 不加载 `.bashrc`，cargo 默认不在 PATH |
| `git reset --hard origin/main` | 保证服务器代码与远端一致，不受本地改动影响 |
| **先前端后后端** | `rust-embed` 编译期扫描 `dist/` |
| `systemctl stop` + `pkill` 兜底 | systemd 可能因旧进程残留起不来 |
| `|| echo "000"` | 防止 `set -e` 在 curl 失败时终止健康检查循环 |
| 检查 `/api/notes` 返回 `401` | 服务活的**唯一**可靠信号（不是 200，是 401） |
| 失败时 `journalctl` | 直接打印 systemd 日志，不用 SSH 上去手动查 |

---

## 五、日常发布流程

```bash
# 本地
cd D:\workspace\rust\todo-app
# 改代码...
git add .
git commit -m "feat: xxx"
git push
```

推送后 **~3–5 分钟**自动完成：

1. GitHub Actions 触发 `CI` → 跑测试
2. GitHub Actions 触发 `Deploy` → SSH 部署

**不需要手动做任何事**。浏览器硬刷新（`Ctrl+Shift+R`）看到新版本。

### 手动触发（比如 Secrets 改了之后重跑）

GitHub 仓库 → **Actions** → **Deploy** → 右上角 **Run workflow** → **Run workflow**。

### 只跑 CI 不部署

```bash
# 创建 PR（不合并），会触发 CI 但不触发 Deploy
git checkout -b test-branch
git push origin test-branch
# 在 GitHub 上开 PR
```

`ci.yml` 有 `pull_request` 触发器，`deploy.yml` 只有 `push` 到 main——PR 只跑测试不部署。

---

## 六、验证清单

每次部署完成后跑一遍：

```bash
# 1. Actions 日志最后一行应为：
#    ✓ 服务已就绪 (api/notes → 401)

# 2. 服务状态
ssh root@服务器IP "systemctl status notes --no-pager"

# 3. 进程
ssh root@服务器IP "ps -ef | grep backend | grep -v grep"
# USER=www, COMMAND=/www/wwwroot/notes/backend

# 4. 端口
ssh root@服务器IP "ss -tlnp | grep -E ':(3002|5433)'"
# 两行 LISTEN

# 5. API
curl -s -o /dev/null -w "%{http_code}\n" http://服务器IP:3002/api/notes
# → 401

# 6. 前端
curl -s -o /dev/null -w "%{http_code}\n" http://服务器IP:3002/
# → 200

# 7. JWT_SECRET 安全项（用默认值伪造 token 应被拒）
FORGED=$(node -e '
const c=require("crypto");const b=s=>Buffer.from(s).toString("base64url");
const h=b(JSON.stringify({alg:"HS256",typ:"JWT"}));
const p=b(JSON.stringify({sub:999,username:"h",exp:Math.floor(Date.now()/1000)+3600}));
const d=h+"."+p;
console.log(d+"."+c.createHmac("sha256","dev-secret-change-me").update(d).digest("base64url"));
')
curl -s -o /dev/null -w "forged -> %{http_code}\n" \
  http://服务器IP:3002/api/me -H "Authorization: Bearer $FORGED"
# → 401（安全）；200 = JWT_SECRET 没生效，立刻修

# 8. 数据持久化（重启后能登录旧账号）
ssh root@服务器IP "systemctl restart notes && sleep 5"
curl -s -X POST http://服务器IP:3002/api/auth/login \
  -H "Content-Type: application/json" \
  -d '{"username":"alice","password":"secret123"}' | head -c 200
# → 返回 token

# 9. 开机自启
ssh root@服务器IP "systemctl is-enabled notes"
# → enabled
```

---

## 七、排查手册

### Actions 日志里常见错误

| 报错 | 原因 | 处理 |
|---|---|---|
| `missing server host` | `SSH_HOST` secret 没配/名错 | Settings → Secrets 检查 |
| `ssh: handshake failed: unable to authenticate` | `SSH_KEY` 内容错 | 确认包含 BEGIN/END 行，无 CRLF |
| `cargo: command not found` | PATH 缺 `.cargo/bin` | deploy.yml 加 `export PATH` |
| `#[derive(RustEmbed)] folder does not exist` | 前端没构建就跑 `cargo test` | ci.yml 把 `npm run build` 移到最前 |
| `Process exited with status 7`（curl 退出码） | `set -e` 被 curl 失败触发 | `curl ... || echo "000"` |
| `./start.sh: line 6: ... Is a directory` | `>>` 指向目录 | 改 systemd 后不再需要 start.sh |
| 健康检查 15 次全 000 | 服务没起来 | 看 `journalctl -u notes -n 40` |

### 服务器上诊断

```bash
# 服务状态
systemctl status notes --no-pager

# 最近日志
journalctl -u notes -n 50 --no-pager

# 实时日志
journalctl -u notes -f

# 只看错误
journalctl -u notes -p err --no-pager

# 端口冲突
ss -tlnp | grep -E ':(3002|5433|3000)'

# 残留进程
ps -ef | grep -E 'backend|postgres' | grep -v grep

# 手动重启并观察
systemctl restart notes && sleep 5 && journalctl -u notes -n 20 --no-pager

# 手动跑一次看完整输出（停掉 systemd 后）
systemctl stop notes
sudo -u www bash -c 'cd /www/wwwroot/notes && ./backend'
# Ctrl+C 后 systemctl start notes
```

### 常见故障对照

| 现象 | 根因 | 修复 |
|---|---|---|
| 服务起不来，日志 `could not access directory pgdata` | 权限 | `chown -R www:www /www/wwwroot/notes/pgdata` |
| 服务起不来，日志 `Address already in use` | 5433 或 3002 被旧进程占 | `systemctl stop notes && pkill -f backend && pkill -u www -f postgres` |
| 进程活但 `/api/notes` 返回 `000` | 监听端口不是 3002 | 确认 `main.rs` 读 `PORT`，`systemctl show notes` 看环境变量 |
| 伪造 token 返回 `200` | `JWT_SECRET` 没生效 | 检查 `/etc/notes-secrets` 是否带引号（必须不带） |
| 重启后能登录但之前数据丢了 | `pgdata` 目录不对 | `systemctl show notes` 看 `PG_DATA_DIR` |
| 前端改了但浏览器看到旧的 | Nginx 缓存或 Rust 二进制没重建 | 确认 `npm run build` 在 `cargo build` 前；清 Nginx 缓存 |
| 启动服务一直 `activating` | PG 初始化慢 | `journalctl -u notes -f` 看进度 |

---

## 八、回滚

### 回滚到上一个 commit

```bash
cd D:\workspace\rust\todo-app

# 看提交历史
git log --oneline -10

# 回滚到指定 commit（新建一个反向 commit，不改历史）
git revert <bad-commit-hash>
git push
```

`git revert` 生成新提交 → 触发 CD → 自动部署旧版本。

### 紧急回退二进制（绕过构建）

服务器上有旧二进制的话：

```bash
# 如果之前备份过
cp /www/wwwroot/notes/backend.bak /www/wwwroot/notes/backend
systemctl restart notes
```

### 数据库回滚

`pgdata` 不在 git 仓库里，**git revert 不影响数据库结构**。如果迁移引入了不兼容的 schema 变更：

```bash
# 停服务
systemctl stop notes

# 恢复 pgdata 备份（需要提前备份！）
tar xzf /www/backup/pgdata-YYYY-MM-DD.tar.gz -C /www/wwwroot/notes/
chown -R www:www /www/wwwroot/notes/pgdata

# 启动
systemctl start notes
```

**所以数据库备份是强制的**（见下节）。

---

## 九、备份

### 每日自动备份（宝塔计划任务）

宝塔 → **计划任务** → 添加 Shell 脚本，每天凌晨执行：

```bash
#!/bin/bash
DATE=$(date +%F)
BACKUP_DIR=/www/backup/notes
mkdir -p $BACKUP_DIR

# 打包整个 pgdata + 附件
tar czf $BACKUP_DIR/pgdata-$DATE.tar.gz \
  /www/wwwroot/notes/pgdata \
  /www/wwwroot/notes/.theseus

# 保留最近 7 天
find $BACKUP_DIR -name 'pgdata-*.tar.gz' -mtime +7 -delete

echo "Backup done: $BACKUP_DIR/pgdata-$DATE.tar.gz"
```

### 手动备份（部署前推荐）

```bash
ssh root@服务器IP "tar czf /www/backup/pgdata-$(date +%F-%H%M).tar.gz \
  /www/wwwroot/notes/pgdata /www/wwwroot/notes/.theseus"
```

---

## 十、安全注意事项

**绝对不要提交到仓库**：

- `start.sh`（含 `JWT_SECRET`）
- `/etc/notes-secrets`
- `.env`
- 任何包含密钥的文件

**`.gitignore` 必须包含**：

```
start.sh
pgdata/
.theseus/
*.log
.env
```

**验证仓库里没有敏感文件**：

```bash
cd /opt/todo-app
git ls-files | grep -E 'start\.sh|pgdata|\.env'
# 应无输出
```

**`JWT_SECRET` 泄露的应急处理**：

```bash
# 1. 生成新密钥
openssl rand -base64 32

# 2. 更新 /etc/notes-secrets
sudo nano /etc/notes-secrets
# 改 JWT_SECRET 那一行

# 3. 重启服务
systemctl restart notes

# 4. 所有用户需要重新登录（旧 token 全部失效）
```

**已知默认值风险**：`auth.rs` 里的 `dev-secret-change-me` 是兜底值。生产环境如果忘了设 `JWT_SECRET`，任何人可用这个默认值伪造 token。**每次部署后用第 6 节的伪造测试确认返回 401**。

---

## 十一、常见操作速查

```bash
# 查看服务状态
systemctl status notes

# 重启
systemctl restart notes

# 看日志
journalctl -u notes -f

# 手动触发部署
# GitHub → Actions → Deploy → Run workflow

# 检查 CD 是否生效（改标题 push 后验证）
curl -s http://服务器IP:3002/ | grep '<title>'

# 查看当前运行的二进制版本时间
ls -la /www/wwwroot/notes/backend

# 对比服务器二进制与最新构建是否一致
md5sum /www/wwwroot/notes/backend \
       /opt/todo-app/backend/target/release/backend
# 两个值应相同

# 测试 JWT 安全性（伪造 token 应被拒）
FORGED=$(node -e '
const c=require("crypto");const b=s=>Buffer.from(s).toString("base64url");
const h=b(JSON.stringify({alg:"HS256",typ:"JWT"}));
const p=b(JSON.stringify({sub:999,username:"h",exp:Math.floor(Date.now()/1000)+3600}));
const d=h+"."+p;
console.log(d+"."+c.createHmac("sha256","dev-secret-change-me").update(d).digest("base64url"));
')
curl -s -o /dev/null -w "%{http_code}\n" \
  http://服务器IP:3002/api/me -H "Authorization: Bearer $FORGED"
# 401 = 安全
```

---

## 十二、流程总结（TL;DR）

**开发者只需做**：

```bash
git add . && git commit -m "..." && git push
```

**系统自动完成**：

1. GitHub Actions 跑测试（CI）
2. 测试通过后 SSH 连服务器（CD）
3. 停服务 → 拉代码 → 前端构建 → 后端构建 → 替换二进制
4. `systemctl start notes`
5. 健康检查 15 次（30 秒内 `api/notes` 返回 401 则成功）
6. 失败自动打印 `journalctl -u notes` 日志

**任何一步失败**：

- Actions 显示红色 ✗
- 点进日志看 `!! 启动超时，日志：` 后的 `journalctl` 输出
- 对照第七节排查

**日常维护只需关注**：

- 每天凌晨自动备份（第九节）
- 每月检查 `cargo clippy` warning（CI 里 `continue-on-error: true` 暂时容忍）
- 服务器磁盘、内存占用（`df -h`、`free -h`）

---

这份文档可以直接保存为 `docs/deploy.md` 或加入项目 README。**新成员入职时读这一份就够了**——从架构到排查都覆盖了。