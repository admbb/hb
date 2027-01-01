# 本地盘点与入口映射

2027-01-01 核对 Documents/smapimath-appstore 的 main 08fe4b8（无暂存或工作树修改）与指定服务器 main 8d6d093。前者是后者祖先。逐文件核对 ios-app、rust-core，有 4 个文件更新、4 个新增，另有 README 更新。SSD 工作区初始为空。保留较新的原生实现。没有根据 GitHub 镜像回写。基线 cargo test 103 项通过。

| 原有能力 | 入口与保留策略 |
| --- | --- |
| .sfgraph、笔记卡片、PNG/PDF、LaTeX/TikZ、示例库 | 品牌菜单，保留宿主回调 |
| 网格、吸附、角度制、缩放复位、符号精确值、一阶和二阶导、连续性追踪 | 视口菜单和代数下的高级设置 |
| 圆锥曲线焦点/准线/离心率、轨迹、变换、自由笔、命令补全、参数动画、数值表 | 工具、代数、对象上下文 |
| 3D 构造、三维 TikZ、图标与启动动画选项 | 品牌菜单 |
| 自由算式实验、动点三角形、圆内接点、发现定值、同名参数联动 | 画板内嵌扩展，保留原生预设和独立参数，FreeGeometry.html 已不在项目中 |
| SSOT 示例、自动拆镜、单镜、回放、调试环境变量、Cmd Z/Shift Z/S/O、Esc | 分镜与高级设置，保留调试入口 |

sfgraph 的版本、smIds、nodes、curves、layers、constructionVis、director.beats、pinnedFormulas、freeGeometry 仍由 sm-ffi 读写。旧文件缺省字段需回落默认值。同步脚本针对上游 crates/smapimath-core，基线 vendor/sampimath.json 的 cdd11b7 全部 SHA-256 一致。不可用独立应用仓库替代上游进行同步。外接盘 AppleDouble 文件会干扰 Git、同步脚本和 XcodeGen，构建时使用去除元数据的源码副本。
