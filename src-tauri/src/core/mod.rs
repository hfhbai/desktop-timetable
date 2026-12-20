// refactor: 组织核心逻辑模块
//! 核心逻辑层：与 Tauri 运行时解耦的纯 Rust 模块，可独立单元测试。
pub mod model;
pub mod conflict;
pub mod schedule;
pub mod storage;
pub mod term;
pub mod ai;
pub mod reminder;
