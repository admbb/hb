# SampiMath (iPad 独立应用)

原生 iPad 动态数学画板应用：Rust 数学内核 (`smapimath-core`) + C ABI (`sm-ffi`) + Swift/UIKit + Metal。

## 目录结构

- `rust-core/vendor/smapimath-core/`：从 `sampimath` 仓库同步的纯 Rust 数学内核快照（当前锁定版本见 `rust-core/vendor/sampimath.json`）
- `rust-core/crates/sm-ffi/`：零外部依赖的 C-ABI 静态库（`libsampimath_core.a`），包含 RFC 8259 JSON 解析器与 `sf_math_*` 接口
- `ios-app/Modules/CSampiMathCore/`：Swift/Metal 桥接头文件与 `module.modulemap`
- `ios-app/Shaders/MathBoard.metal`：Metal 矢量描边与区域填充着色器
- `ios-app/App/`：独立 iPad UIKit 应用（支持 `.sfgraph` 打开/导出、Liquid Glass 工具栏、Apple Pencil 与触控手势）
- `project.yml`：XcodeGen 工程配置

## 构建步骤

```bash
# 1. 编译 Rust 静态库并生成 SampiMathCore.xcframework (iOS 设备 + 模拟器)
./scripts/build-rust-ios.sh

# 2. 生成 Xcode 工程
xcodegen generate

# 3. 编译 iPad 模拟器版本（或直接用 Xcode 打开 SampiMath.xcodeproj）
./scripts/build-app.sh
```

## 同步数学内核

```bash
python3 scripts/sync-sampimath.py /path/to/sampimath <commit-sha>
```

## 运行 Rust 测试

```bash
cargo test --manifest-path rust-core/Cargo.toml
```
