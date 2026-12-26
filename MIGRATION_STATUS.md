# Sparkseed-Rust版 迁移状态与实测总报告 (`MIGRATION_STATUS.md`)

> **基线仓库**：`sparkseed` commit `2f01fa6dc96b8e5192adc8345ddf15c721f9f47c`（`v0.7.4`）
> **目标公开仓库**：[thewnz/Sparkseed-Rust-](https://github.com/thewnz/Sparkseed-Rust-)
> **当前构建工具链**：`stable-x86_64-pc-windows-gnu`（`rustc 1.101.0` / `cargo 1.101.0`），`unsafe_code = "forbid"`，**0 第三方 crates 依赖**
> **Release 单二进制体积**：`484 KB`（`sparkseed-core-cli.exe`）
> **Node / 测试环境**：Node `v24.16.0`（`win32-x64`），原项目测试 **319 / 319 全部通过**，Rust 单元测试 **21 / 21 全部通过**

---

## 1. 已完成阶段总览

| 阶段 | 分支 / Commit | 迁移模块 | 核心产出与回退开关 |
| :--- | :--- | :--- | :--- |
| **Phase 0** | `feat/phase-0-baseline` (`3abc075`) | 基线锁定与工作区 | 锁定 `2f01fa6`、建立 `Cargo.toml` 与 `scripts/bench-phase0.mjs` |
| **Phase 1** | `feat/phase-1-security-ranking` (`5a2794e`) | `security.rs` / `venue.rs` / `ranking.rs` | SSRF/路径沙箱守卫、顶刊/顶会/权威分层评分、启发式排序、`SPARKSEED_RUST_CORE=0` |
| **Phase 2** | `feat/phase-2-search-engine` (`e805fc7`) | `search.rs` | 18 源结果去重合并、DOI/arXiv 清洗、盗版与 OA 白名单、下载 URL 守卫、`SPARKSEED_RUST_SEARCH=0` |
| **Phase 3** | `feat/phase-3-layout-and-perf` (`bc5b606`) | `layout.rs` + `search.rs` 排序键优化 | AABB/压线碰撞检测、防重叠排布、中性色判定、中英文混排折行、`SPARKSEED_RUST_FIGURE=0` |
| **Phase 4** | `feat/phase-4-text-and-security-core`（当前） | `text.rs` / `markdown.rs` | 密钥键名脱敏判定、`<think>/<thinking>` 剥离、SVG XSS 守卫、Markdown 大纲/双链/标签/待办解析 |

---

## 2. 同输入实测性能对比（Node `v24.16.0` vs Rust Release）

> 所有基准均在同一台 Windows 11 x64 机器、同一套脱敏合成数据下重复测量 10 轮以上。

| 基准任务 | 原版 JS (`p50 / p95`) | Rust Release (`p50 / p95`) | 加速比 (`p50 / p95`) | 差分对拍 | 切换建议 |
| :--- | :---: | :---: | :---: | :---: | :--- |
| **1,000 篇论文分层与启发式重排** (Phase 1) | `1.528 / 3.638 ms` | `1.005 / 1.194 ms` | **`1.52× / 3.05×`** | 11 组期刊 + 14 主机：**0 差异** | 尾延迟收益显著，待 N-API 接入热路径 |
| **1,800 条 18 源去重合并与排序** (Phase 2 优化前) | `21.937 / 23.540 ms` | `11.781 / 13.332 ms` | `1.86× / 1.77×` | 9 URL + 600 合并：**0 差异** | 排序键重复计算限制了收益 |
| **1,800 条 18 源去重合并与排序** (Phase 3 预计算优化后) | `22.981 / 25.305 ms` | **`7.418 / 7.959 ms`** | **`3.10× / 3.18×`** | 9 URL + 600 合并：**0 差异** | **强收益**：推荐优先接入热路径 |
| **300×40 标签重叠与压线几何质检** (Phase 3) | `0.619 / 1.417 ms` | **`0.155 / 0.272 ms`** | **`3.99× / 5.21×`** | 4 折行 + `174/817`：**0 差异** | **强收益**：无 GC 抖动，适合密集布局 |
| **大段 Markdown ×20 + 200 次 `<think>` 剥离** (Phase 4) | `3.194 / 4.351 ms` | `2.765 / 3.143 ms` | `1.15× / 1.38×` | 12 密钥 + 大纲/双链/待办：**0 差异** | **收益有限**：V8 RegExp 已很快，主要价值在于统一后端契约与安全规则 |

---

## 3. 过程中发现的边界问题与架构洞察

1. **已修复的 Rust 初版边界 bug**：
   - Phase 1 `security.rs`：`::ffff:8.8.8.8`（公网 IPv4-mapped IPv6）初版误落入 `fail closed`，已修复为先解析 `Ipv4Addr` 再按私网规则判断。
   - Phase 3 `layout.rs`：单测误将 `#111827`（通道差 `39-17 = 22 > 18`）当成中性灰，已对齐 JS `figure-quality.mjs` 的 `<= 18` 阈值。
2. **记录在案的原版 JS 安全/规范待加固项**（为保持严格行为对照，暂未改动原 JS）：
   - `desktop/paper-search.mjs` 的 `isTrustedOaPdfUrl("https://user:pass@arxiv.org/a.pdf")` 未拦 URL 凭据（仅 `validateDownloadUrl` 拦截）；后续统一安全层可收紧。
3. **诚实的 Rust 价值结论**：
   - **高价值热点**：多源去重合并排序（**3.1×+**）、几何碰撞与防重叠（**4.0×–5.2×**）、安全边界核（`unsafe_code = "forbid"`）。
   - **低收益热点**：纯正则短文本解析（`1.15×–1.38×`），在 Electron 渲染层内跨进程调用 CLI 反而不划算，仅适合在未来 **N-API 进程内绑定** 或 **Tauri 2 纯 Rust 后端** 形态下启用。

---

## 4. 未覆盖项与下一步前置条件

- **未测试平台**：macOS（`arm64` / `x64`）与 Linux 尚未验证；本机无 MSVC Build Tools，当前仅使用 `x86_64-pc-windows-gnu` 构建（需 ASCII `CARGO_TARGET_DIR` 规避 MinGW `ld` 对中文路径的限制）。
- **未迁移的重依赖模块**：
  1. **18 源真实 HTTP 并发抓包**：需引入 `tokio` + `reqwest`（crates.io）。
  2. **SQLite 持久化与 FTS5**：需引入 `rusqlite`（bundled C/SQLite 与 MinGW/MSVC 链接验证）。
  3. **进程内绑定 / 桌面壳减重**：需 `napi-rs` 或 **Tauri 2**（复用现有 63K 行 React 19 前端，替换 Electron 壳以实测冷启动与空闲 RSS）。
- **数据与用户安全**：原 `c:\Users\lenovo\Desktop\移植\sparkseed` 仓库与用户真实数据均未做任何修改；所有迁移分支与旧版 JS 实现独立并存，支持随时通过环境变量回退：
  - `SPARKSEED_RUST_CORE=0`
  - `SPARKSEED_RUST_SEARCH=0`
  - `SPARKSEED_RUST_FIGURE=0`
