<!-- docs: 编写项目说明文档，介绍架构与构建方式 -->
# 桌面课表

教师个人 Windows 桌面课表应用：固定周课表管理、临时换课/顶课、冲突检查、上课提醒、教师课表导入、学期日历、应用更新。

## 技术架构

- **前端**：原生 HTML/CSS/JS（`src/`），零构建链，最大化复用已打磨的视觉原型。
- **后端**：Rust + Tauri v2（`src-tauri/`），负责数据持久化、系统通知、托盘、开机启动、AI 识别调用。
- **数据**：本地 JSON 文件（系统 app data 目录），支持导出备份到 U 盘（不含 API Key）。

```
desktop-timetable/
├── src/                    # 前端（主窗口 index.html + 悬浮窗 floating.html + 数据层 app-data.js）
├── src-tauri/
│   ├── src/
│   │   ├── core/           # 纯逻辑层（数据模型/冲突检查/作息/学期/存储/AI），可单元测试
│   │   ├── commands.rs     # Tauri 命令（前端 ↔ Rust 桥接）
│   │   └── lib.rs          # 入口 + 托盘 + 悬浮窗
│   ├── Cargo.toml
│   └── tauri.conf.json
└── .github/workflows/      # Windows exe 自动构建
```

## 核心业务规则

- 固定周课表：周一至周五，每周相同；临时调整只影响指定日期。
- 冲突检查：**老师不撞课**（同一老师同一节次只一个班）+ **班级不撞课**（同一班级同一节次一门课）。
- 作息：周一至周五共用，上课节次 + 命名休息时段；休息不提醒、不在悬浮窗展示。
- 提醒：课前 N 分钟 + 上课开始，Windows 系统通知；开机启动、关窗进托盘。
- 导入教师课表仅作换课冲突参考，允许忽略冲突导入。

## 本地开发

```bash
# 后端单元测试（验证核心逻辑）
cd src-tauri && cargo test --lib

# 前端预览（浏览器直接打开，数据存 localStorage）
# 打开 src/index.html 即可，无需构建

# 桌面运行（Linux/macOS 需先装 Tauri 系统依赖）
# 首次需安装 CLI：npm install -g @tauri-apps/cli@2
cd src-tauri && npx tauri dev
```

## 构建 Windows 安装包

在 Windows 机器（或 GitHub Actions）上：

```bash
npm install -g @tauri-apps/cli@2
cd src-tauri
npx tauri build
```

产物在 `src-tauri/target/release/bundle/`（NSIS `.exe` + MSI `.msi`）。

## 已知限制（当前阶段）

1. Windows 系统能力（托盘、通知、开机启动、悬浮窗置顶）已实现代码，但需在 Windows 真机验证行为。
2. AI 图片识别需用户配置真实的多模态接口（Base URL + API Key + 模型名），端到端需真实 API。
3. Excel 导入的前端解析、应用更新的下载安装流程待接入（后端接口已预留）。
