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

## 动态几何

在顶部选择「动态几何」，进入原生全屏画布。Swift 负责绘制和手势，Rust 负责几何计算、算式求值、扫频和分镜状态。画布与主画板共用会话，随 `.sfgraph` 保存。

- 选择圆内接动点或动点三角形，点选图元后可多选、组合算式或绘函数。「•••」中的「发现定值」给出数值采样候选，仍需数学证明。
- 打开函数视口后，可添加对比曲线，切换幽灵全图与探究描迹。描迹采样仅在当前操作期间保留。
- 选择正式层或草图层，在「边画边导」中添加新镜。「仅本镜」用于临时算式，演播时可复原本镜。切换分镜后撤销历史重置。
- 默认使用独立动点。要与主画板同步，在「•••」的「画板联动」中选择动点或启用同名参数同步。动点共享归一化进度，两个预设场景各自计算坐标。
