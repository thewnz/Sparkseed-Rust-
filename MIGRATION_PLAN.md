# Sparkseed → `Sparkseed-Rust版` 架构审计与渐进式迁移计划 (`MIGRATION_PLAN.md`)

> **文档状态**：只读审计阶段产出（未修改原项目文件、未安装任何工具、未创建远程仓库）
> **基线仓库**：`c:\Users\lenovo\Desktop\移植\sparkseed`（Sparkseed `v0.7.4`）
> **基线 Commit**：`2f01fa6dc96b8e5192adc8345ddf15c721f9f47c`（分支 `main`）
> **目标新仓库名**：`Sparkseed-Rust版`

---

## 1. 只读审计基线（已验证事实 vs 推测）

### 1.1 已验证事实（Verified Facts）

| 审计维度 | 实测数据 / 代码事实 |
| :--- | :--- |
| **Git 基线** | Commit `2f01fa6dc96b8e5192adc8345ddf15c721f9f47c` (`Release Sparkseed 0.7.4...`)；工作区存在 3 个未跟踪文档文件：`AGENTS.md`、`docs/component-review.md`、`docs/sparkseed-review-next.md`。 |
| **本机工具链** | Node `v24.16.0`、npm `11.13.0`、`rustc 1.96.0 (ac68faa20 2026-05-25)`、`cargo 1.96.0`（Rust 工具链已就绪，无需额外安装）。 |
| **代码规模** | 总计 **106,802 行**：`src/`（119 文件，63,352 行 React 19 + CSS + MJS）、`desktop/`（124 文件，37,210 行 Electron 主进程与业务逻辑）、`test/`（58 文件，6,240 行自动化测试）。 |
| **现有测试基线** | `npm test`（`node --test`）**319 / 319 全部通过**，测试执行耗时 **7.13 s**（进程总耗时 **7.78 s**）。 |
| **运行架构与入口** | Electron `45.3.0` + React `19.3.1` + Vite `8.3.8`；入口 `desktop/entry.mjs` → `desktop/main.mjs`（单文件 **3,883 行 / 206.1 KB**）；预加载桥 `desktop/preload.cjs`（225 行）通过 `contextBridge.exposeInMainWorld('recorder', ...)` 暴露 191+ 个 IPC 通道。 |
| **持久化与数据格式** | 使用 Node 内置 `node:sqlite` (`DatabaseSync`)，开启 `WAL`、`busy_timeout=5000`、`synchronous=NORMAL`、`foreign_keys=ON`；由 `desktop/store.mjs` 统一挂载 7 个子 Store（`papers`、`evidence`、`work`、`studio`、`notes`、`automation`、`agentWorkbench`）。敏感密钥使用 Electron `safeStorage` 加密后以 Base64 存入 `settings` 表。 |
| **现有原生/重型依赖** | `pdfjs-dist`（在 `desktop/pdf-worker.mjs` 通过 `node:worker_threads` 解析 PDF）+ `@napi-rs/canvas`（本身已是 Rust 原生模块，用于裁剪 PDF 插图）、`pptxgenjs`、`jszip`、`mathlive`、`katex`、`shiki`。 |
| **构建产物基线** | `dist/` 现有体积 **20.57 MB**；打包目标覆盖 Windows (`nsis x64`) 与 macOS (`dmg/zip arm64+x64`)。 |
| **最大后端文件（维护与性能热点）** | `main.mjs` (3,883 行)、`paper-search.mjs` (1,486 行)、`agents.mjs` (825 行)、`paper-store.mjs` (686 行)、`scientific-figure.mjs` (523 行)、`flow-assembly-session.mjs` (471 行)、`paper-domain-search.mjs` (470 行)、`work-store.mjs` (459 行)、`composite-flow.mjs` (436 行)、`flow-assembly.mjs` (370 行)。 |

### 1.2 待实测项与推测（Hypotheses to Measure in Phase 0）

> 以下指标在只读审计阶段尚未启动 GUI 进程实测，将在 Phase 0（基线采集阶段）使用固定脱敏数据集与自动化脚本实测记录 p50/p95：
- **冷启动延时**：推测 Electron 45 主进程加载 50+ 个 ESM 模块与渲染进程初始化在 1.2s–2.5s 区间。
- **常驻内存（RSS）**：推测空闲态 220–380 MB，加载 36 页双语 PDF + 18 源检索峰值 500–900 MB（主要受 Chromium 渲染进程与 `pdfjs-dist` JS 堆影响）。
- **CPU 热点分布**：推测主要集中在（1）18 源并发学术检索的 JSON 解析、归一化、去重与启发式排序；（2）SQLite 大规模文献/笔记检索与 JSON 字段提取；（3）PDF 文本提取与版面分块；（4）科研矢量图防重叠几何计算（`scientific-figure.mjs` / `flow-layout.mjs`）。

---

## 2. 四种演进路线客观对比

> **架构师原则**：不以“语言替换”为成功标准，而以**实测启动、内存、性能与长期可维护性收益**为准。

| 路线 | 预计收益（启动/内存/性能/可维护性） | 适配成本 | 回归风险 | 维护难度 | 综合排序 |
| :--- | :--- | :---: | :---: | :---: | :---: |
| **路线 A：保持原语言（JS/TS）优化** | **中**：拆分 3,883 行 `main.mjs`、延迟加载模块可显著降启动延时与提升可维护性；但无法突破 V8 单线程计算与 Electron 内存下限。 | **低** | **低** | **低** | 🥈 第 2 |
| **路线 B：仅以 Rust (`napi-rs`) 替换性能热点** | **中高（局部极佳）**：18 源并发检索、去重排序、安全校验、PDF/SVG 几何计算可获 3–10× 吞吐与更低峰值内存；但 Electron 壳的冷启动与基础 RSS 仍受 Chromium 限制。 | **中** | **低–中** | **中**（双语言构建） | 🥉 第 3 |
| **路线 C：渐进式迁移核心模块（`sparkseed-core` + N-API，后期可选 Tauri 2 壳）** | **高**：先以 Rust 重构核心引擎与存储层（解耦 `main.mjs`、统一类型安全与错误模型、释放并发与计算性能），保留 63K 行 React 19 UI；核心稳定后按需评估 Tauri 2 替换 Electron，实现包体与基础内存质变。 | **中–高** | **低–中**（每阶段可回退） | **中** | 🥇 **第 1（推荐）** |
| **路线 D：完整 Rust 重写（含原生 Rust GUI 如 egui/iced）** | **极高（理论）**：但放弃 63K 行 React 19 UI 意味着重写 `MathLive`、`KaTeX`、`Shiki`、双语 PDF 精排、`Draw.io` 画板，极易烂尾或功能大幅缩水。 | **极高** | **极高** | **极高** | ❌ **不推荐** |

### 诚实的架构结论
1. **如果只看“可维护性”**：当前最大痛点是 `desktop/main.mjs`（3,883 行单体路由）与跨模块弱类型契约，**单靠 JS 模块化拆分即可解决 50% 的问题**，并不需要为了拆分而强行引入 Rust。
2. **Rust 真正有不可替代价值的场景**：
   - **高并发 I/O + 结构化归并**：18 源学术检索（`tokio` + `reqwest` + `serde`）并发调度、超时取消、SSRF 底层网络守卫与去重排序。
   - **安全与边界内核**：`realpath` 沙箱校验、SSRF（回环/CGNAT/IPv4-mapped IPv6）拦截、密钥脱敏与策略引擎，Rust 的类型系统与内存安全可大幅降低回归风险。
   - **重计算与持久化**：SQLite（`rusqlite` + FTS5）全文索引与事务内核、SVG 几何防重叠布局、PDF 文本与版面解析。
   - **远期壳层减重**：当核心业务已收敛至 `sparkseed-core`（纯 Rust crate）时，迁移至 **Tauri 2**（复用现有 63K 行 React 19 前端）只需重写薄胶水层，即可将安装包从 ~100MB+ 压至 ~20MB 级、空闲内存减半。

---

## 3. 模块依赖图与迁移顺序

```mermaid
flowchart TD
    UI["src/ (63K LOC React 19 UI)"] --> Bridge["desktop/preload.cjs (191+ IPC)"]
    Bridge --> Main["desktop/main.mjs (3,883 LOC 路由/生命周期)"]

    Main --> P1["Phase 1: 安全边界与纯算法内核<br/>(SSRF/realpath/venue-tiers/search-rank)"]
    Main --> P2["Phase 2: 18源并发检索与下载引擎<br/>(paper-search / paper-domain-search)"]
    Main --> P3["Phase 3: SQLite 持久化与全文检索内核<br/>(store / paper-store / note-store / work-store)"]
    Main --> P4["Phase 4: 矢量排版与 PDF 解析引擎<br/>(scientific-figure / flow-layout / pdf-worker)"]
    Main --> P5["Phase 5 (可选): Tauri 2 壳层替换 Electron<br/>(保留 React UI，替换窗口/托盘/快捷键/safeStorage)"]

    subgraph RustWorkspace ["Sparkseed-Rust版 (Cargo Workspace)"]
        Core["crates/sparkseed-core (纯 Rust 业务逻辑)"]
        Napi["crates/sparkseed-napi (N-API 绑定，供 Electron 过渡期调用)"]
        Tauri["src-tauri/ (Phase 5 可选桌面壳)"]
        Napi --> Core
        Tauri --> Core
    end

    P1 -.-> Napi
    P2 -.-> Napi
    P3 -.-> Napi
    P4 -.-> Napi
```

---

## 4. 功能对照表与数据/接口兼容要求

### 4.1 数据与接口兼容红线
1. **SQLite 数据库 100% 向前/向后兼容**：
   - 严禁破坏现有 `ideas`、`settings`、`idea_ratings`、`idea_origins`、`papers`、`notes`、`research_work`、`agent_workbench` 等表结构与 JSON 字段格式。
   - Rust 侧使用 `rusqlite`（bundled SQLite，确保与 Node `node:sqlite` 同代 WAL 兼容），保持 `PRAGMA journal_mode=WAL`、`foreign_keys=ON`、`busy_timeout=5000`。
2. **IPC 契约零破坏**：
   - `window.recorder.*` 暴露的全部 191+ 方法签名、返回值结构与错误文案保持一致；迁移期间通过适配层在 `desktop/` 内无缝切换实现。
3. **密钥与隐私边界**：
   - 不迁移/不解密用户真实 `safeStorage` 密钥至明文；所有测试与基准使用脱敏样例。

### 4.2 分阶段迁移计划、工作量与验收指标

| 阶段 | 迁移单元（最小可独立验证） | 预计工作量 | 验收指标与测试 | 回退开关 |
| :--- | :--- | :---: | :--- | :--- |
| **Phase 0** | **基线锁定与仓库初始化**：在隔离分支 / 新仓库 `Sparkseed-Rust版` 建立 Cargo Workspace 骨架与性能基准脚本（冷启动、RSS、检索/排序/SQLite 脱敏基准）。 | 1–2 天 | 锁定基线 commit `2f01fa6`；产出可复现的 p50/p95/RSS/包体基线报告；`npm test` 319/319 通过。 | 无业务改动 |
| **Phase 1** | **安全守卫 + 权威分层与启发式排序**：将 `venue-tiers.mjs`、`paper-domain-search.mjs` 启发式评分、以及 SSRF/路径沙箱校验迁入 `sparkseed-core` + `sparkseed-napi`。 | 3–4 天 | `cargo fmt/check/clippy/test` 全绿；319 项原有测试全绿；新增边界/模糊测试（IPv4-mapped IPv6、CGNAT、路径穿越）；排序吞吐 ≥ 3×，输出与旧版逐字段一致。 | `SPARKSEED_RUST_CORE=0` 回退至原 JS |
| **Phase 2** | **18 源并发学术检索与去重引擎**：将 `paper-search.mjs` 的并发抓取、取消控制、归一化、去重合并与安全下载迁入 Rust（`tokio` + `reqwest`）。 | 5–7 天 | 同一脱敏/Mock 18 源压测：p95 延迟降低 ≥ 25%，峰值内存降低 ≥ 30%；断网/超时/私网重定向拦截 100% 覆盖；旧版 319 测试全绿。 | `SPARKSEED_RUST_SEARCH=0` 回退至原 JS |
| **Phase 3** | **SQLite 持久化与 FTS5 检索引擎**：将 `store.mjs`、`paper-store.mjs`、`note-store.mjs`、`work-store.mjs` 的高频查询与事务迁入 Rust。 | 6–8 天 | 10,000 篇脱敏文献/笔记基准：查询 p95 ≤ 15ms；与旧版 SQLite 文件双向读写无损；`branchSession`/`rewindSession` 事务一致性 100% 通过。 | `SPARKSEED_RUST_STORE=0` 回退至 `node:sqlite` |
| **Phase 4** | **矢量排版与 PDF 文本解析热点**：评估并迁移 `flow-layout.mjs`、`scientific-figure.mjs` 几何防重叠计算；对比 `pdfjs-dist` 与 Rust PDF 库（如 `pdfium-render` / `lopdf`）的中文/双栏提取准确率。 | 5–8 天 | 若 Rust PDF 准确率低于 `pdfjs-dist` 则**不切换 PDF**（仅切换 SVG 布局）；SVG 压线质检保持 `0` 回归，计算耗时降低 ≥ 50%。 | `SPARKSEED_RUST_FIGURE=0` |
| **Phase 5 (可选门控)** | **Tauri 2 壳层评估与替换**：仅在 Phase 1–4 实测收益达标且团队确认后启动，复用 63K 行 React 前端，替换 Electron 壳、托盘、快捷键、`safeStorage` 与内嵌学术浏览器。 | 10–15 天 | 冷启动延时降低 ≥ 50%，空闲 RSS 降低 ≥ 40%，安装包体积降低 ≥ 60%；Windows + macOS 双端全量验收。 | 保留 Electron 构建脚本独立发行 |

---

## 5. 每阶段强制验证清单与回滚策略

1. **静态与单元门禁**：
   - `cargo fmt --all -- --check`
   - `cargo check --workspace --all-targets`
   - `cargo clippy --workspace --all-targets -- -D warnings`
   - `cargo test --workspace`
2. **原有项目兼容门禁**：
   - `npm test`（必须保持 **319/319 全部通过**，严禁修改旧断言制造通过）
   - `npm run build` & `git diff --check`
3. **性能对比门禁**：
   - 同一机器、同一脱敏输入，重复测量至少 5 次，汇报原始日志、p50/p95、RSS、CPU、吞吐与包体变化。
   - **硬规则**：若正确性不通过或无可靠性能/可维护性收益，**不得切换默认实现**。
4. **回滚方法**：
   - 运行时：通过环境变量 `SPARKSEED_RUST_*=0` 一键切回旧 JS 实现，零数据迁移成本。
   - 代码级：每阶段在独立特性分支开发，未达标直接丢弃或保留在开关后，不污染主干。

---

## 6. 待确认事项（进入实施前）

在进入 Phase 0（初始化新仓库 `Sparkseed-Rust版` 并采集基线）之前，请确认：
1. **路线选择**：是否同意采用 **路线 C（先以 `sparkseed-core` + `napi-rs` 渐进迁移核心模块，保留 63K 行 React 19 UI 与回退开关，Phase 5 再视实测收益决定是否切 Tauri 2）**？
2. **新仓库存放位置**：本地 `Sparkseed-Rust版` 仓库是建在 `c:\Users\lenovo\Desktop\移植\Sparkseed-Rust版` 吗？以及是否需要我协助通过 `gh` CLI 在 GitHub 创建同名私有/公开仓库？
