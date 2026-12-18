# Notes — Rust 全栈练习项目

一个用 **Axum + SQLx + PostgreSQL + Vue 3** 搭建的全栈笔记应用。支持用户注册登录、笔记 CRUD、Markdown 渲染、搜索、图片附件上传，打包为单二进制。

---

## 功能

- **用户认证**：注册 / 登录，Argon2 密码哈希，JWT 签发与校验
- **笔记管理**：创建、读取、更新、删除，按用户隔离
- **Markdown 渲染**：服务端用 `pulldown-cmark` 渲染 + `ammonia` 消毒，前端 `v-html` 展示
- **搜索**：按标题或内容模糊匹配（`ILIKE`）
- **附件**：图片/文件上传、预览、下载、删除，路径按笔记分组
- **后台清理**：定时扫描磁盘孤儿文件，`CancellationToken` 优雅关闭
- **单二进制部署**：前端通过 `rust-embed` 编译期嵌入，PostgreSQL 通过 `postgresql_embedded` 随程序启动
- **测试**：6 个集成测试覆盖认证、CRUD、隔离、搜索、Markdown 渲染

---

## 技术栈

| 层次 | 选型 |
|---|---|
| 后端框架 | Axum 0.8 |
| 异步运行时 | Tokio |
| 数据库访问 | SQLx 0.8（编译期检查、migrations） |
| 嵌入式 PostgreSQL | `postgresql_embedded` 0.22（bundled feature） |
| 密码哈希 | `argon2` 0.5.3 |
| JWT | `jsonwebtoken` 12（`rust_crypto` feature） |
| Markdown | `pulldown-cmark` + `ammonia` |
| 静态资源嵌入 | `rust-embed` 8 |
| 前端框架 | Vue 3（Composition API + `<script setup>`） |
| 路由 | `vue-router` |
| HTTP 客户端 | Axios（带请求/响应拦截器） |
| 构建工具 | Vite |

---

## 项目结构

```text
todo-app/
├── backend/
│   ├── src/
│   │   ├── lib.rs
│   │   ├── main.rs
│   │   ├── db.rs
│   │   ├── error.rs
│   │   ├── auth.rs
│   │   ├── models.rs
│   │   ├── markdown.rs
│   │   ├── notes.rs
│   │   └── attachments.rs
│   ├── migrations/
│   ├── tests/notes_test.rs
│   └── Cargo.toml
└── frontend/
    ├── src/
    │   ├── main.ts
    │   ├── App.vue
    │   ├── api.ts
    │   ├── router/index.ts
    │   └── views/
    │       ├── LoginPage.vue
    │       └── NotesPage.vue
    ├── vite.config.ts
    └── package.json
```

---

## 快速开始

### 前置条件

- Rust 1.92+（`postgresql_embedded` 0.22 的最低要求）
- Node.js 18+

不需要 Docker，也不需要系统安装 PostgreSQL。

### 构建与运行

```bash
cd frontend
npm install
npm run build

cd ../backend
cargo build --release

./target/release/backend.exe
```

打开 `http://localhost:3000`，注册账号即可使用。

### 开发模式

```bash
# 终端 A
cd backend && cargo run

# 终端 B
cd frontend && npm run dev
```

打开 `http://localhost:5173`。

---

## 测试

```bash
# 终端 A：让嵌入式 PG 跑起来
cd backend && cargo run --release

# 终端 B：跑测试
cd backend
DATABASE_URL="postgres://postgres:postgres@localhost:5433/todo" cargo test
```

---

## 已知坑

| 现象 | 处理 |
|---|---|
| npm EPERM | 改 npm prefix 到用户目录 |
| curl 报 `Bad hostname` | bash 用 `\` 续行，不要用 cmd 的 `^` |
| `postgresql_embedded` 无 `runtime-tokio` | feature 名是 `tokio` |
| `Command error: stdout=; stderr=` | 5433 被残留 `postgres.exe` 占，先 taskkill |
| `jsonwebtoken 12` panic | 加 `features = ["rust_crypto"]` |
| `invalid credentials` 突然出现 | 数据目录密码漂移，删 `~/.theseus/pgdata/todo` 重启 |
| `cargo test` 报 `拒绝访问 (os error 5)` | 同一 target bin 被占用，停掉 `cargo run` |
| `TestServer::new` 无 `unwrap` 方法 | `axum-test 0.17` API 变更，去掉 `.unwrap()` |

### 常用清理命令

```bash
netstat -ano | grep -E ':(3000|5433)' | awk '{print $5}' | sort -u | xargs -r -I{} taskkill //PID {} //F
rm -rf ~/.theseus/pgdata/todo
```

---

## License

练习项目，自由使用。