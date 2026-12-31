  import UIKit

  struct MathToolDef {
    let id: String
    let title: String
    let help: String
    let svgPath: String
    let pattern: String
    var numericLabel: String? = nil
    var defaultValue: Double = 0
    var isMulti: Bool = false
  }

  struct MathToolGroup {
    let name: String
    let ids: [String]
    let extra: Bool
  }

  struct MathSnippet {
    let title: String
    let tag: String
    let snippet: String
  }

  struct MathDemoTemplate {
    let id: String
    let title: String
    let tag: String
    let curves: [String]
    let nodes: [[Any]]
    let box: [Double]
  }

  struct MathKeypadItem {
    let label: String
    let token: String
    let role: String  // "num" | "var" | "fn" | "op" | "primary"
    let wide: Bool
  }

  enum MathCatalog {
    static let numericSpecs: [String: (String, Double)] = [
      "circleRadius": ("半径", 2),
      "fixedSegment": ("长度", 3),
      "fixedAngle": ("角度 °", 60),
      "regular": ("边数", 5),
      "rotateTool": ("角度 °", 90),
      "scaleTool": ("比例", 2),
    ]

    static let multiIDs: Set<String> = ["many", "chain", "fit"]

    static let tools: [MathToolDef] = [
      MathToolDef(id: "move", title: "移动", help: "蓝点自由拖动，绿点沿对象移动，双指缩放", svgPath: "M3 2L18 12L11 13L15 20L12 22L8 14L3 19Z", pattern: ""),
      MathToolDef(id: "point", title: "点", help: "点选画布，靠近图形可吸附", svgPath: "M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0", pattern: ""),
      MathToolDef(id: "segment", title: "线段", help: "点选两个端点", svgPath: "M4 18L20 6M3 17h2v2H3ZM19 5h2v2h-2Z", pattern: "pp"),
      MathToolDef(id: "line", title: "直线", help: "点选直线上两点", svgPath: "M1 20L23 4M6 15h2v2H6ZM16 7h2v2h-2Z", pattern: "pp"),
      MathToolDef(id: "circle", title: "圆", help: "先点圆心，再点圆上一点", svgPath: "M12 12h9M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0", pattern: "pp"),
      MathToolDef(id: "polygon", title: "三角形", help: "依次点选三个顶点", svgPath: "M3 20L10 4L21 20Z", pattern: "ppp"),
      MathToolDef(id: "midpoint", title: "中点", help: "点选两个端点", svgPath: "M2 12H22M2 9v6M22 9v6M10 12a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", pattern: "pp"),
      MathToolDef(id: "intersection", title: "交点", help: "点选两条线或圆，函数交点直接点交叉处", svgPath: "M3 3L21 21M3 21L21 3M9 12a3 3 0 1 0 6 0a3 3 0 1 0 -6 0", pattern: "ss"),
      MathToolDef(id: "parallel", title: "平行线", help: "先选直线或线段，再点一点", svgPath: "M2 12L17 2M6 22L21 12", pattern: "lp"),
      MathToolDef(id: "perpendicular", title: "垂线", help: "先选直线或线段，再点一点", svgPath: "M2 18H22M10 3V22M10 13H15V18", pattern: "lp"),
      MathToolDef(id: "circumcircle", title: "外接圆", help: "点选三个不共线的点", svgPath: "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M12 3L4 16H20Z", pattern: "ppp"),
      MathToolDef(id: "distance", title: "距离", help: "点选两点测量距离", svgPath: "M2 16H22M2 12v8M22 12v8M8 8h8", pattern: "pp"),
      MathToolDef(id: "angle", title: "角度", help: "点选三点，第二点为顶点", svgPath: "M21 19H3L17 3M12 19Q12 14 9 12", pattern: "ppp"),
      MathToolDef(id: "bisector", title: "角平分线", help: "依次选三点，第二点为顶点", svgPath: "M21 19H3L17 3M3 19L21 11", pattern: "ppp"),
      MathToolDef(id: "noteText", title: "文字", help: "输入文字，点击画布放置", svgPath: "M4 5H20M12 5V20M8 20H16M4 5V9M20 5V9", pattern: ""),
      MathToolDef(id: "pen", title: "画笔", help: "按住并拖动画笔，抬起结束", svgPath: "M3 21L5 15L17 3L21 7L9 19ZM14 6L18 10", pattern: ""),
      MathToolDef(id: "select", title: "选择", help: "点击对象打开代数与属性", svgPath: "M4 9V4H9M15 4H20V9M20 15V20H15M9 20H4V15M9 9L19 14L14 15L13 20Z", pattern: ""),
      MathToolDef(id: "ray", title: "射线", help: "选择端点和方向点", svgPath: "M3 18L22 4M2 17h2v2H2ZM16 4H22L21 10", pattern: "pp"),
      MathToolDef(id: "vectorFrom", title: "复制向量", help: "先选向量，再选新起点", svgPath: "M3 15L15 3M8 3H15V10M9 21L21 9M14 9H21V16", pattern: "vp"),
      MathToolDef(id: "arrow", title: "向量", help: "选择起点和终点", svgPath: "M3 19L20 5M12 6L20 5L18 13", pattern: "pp"),
      MathToolDef(id: "normalBisector", title: "中垂线", help: "选两点作垂直平分线", svgPath: "M2 12H22M12 2V22M6 10V14M18 10V14M12 8H16V12", pattern: "pp"),
      MathToolDef(id: "semicircle", title: "半圆", help: "依次选直径两端", svgPath: "M2 16A10 10 0 0 1 22 16Z", pattern: "pp"),
      MathToolDef(id: "arc", title: "圆弧", help: "依次选圆心、起点、方向点", svgPath: "M4 20V4A16 16 0 0 1 20 20", pattern: "ppp"),
      MathToolDef(id: "sector", title: "扇形", help: "选择圆心、起点和方向点", svgPath: "M4 20V4A16 16 0 0 1 20 20Z", pattern: "ppp"),
      MathToolDef(id: "circumcirclearc", title: "三点弧", help: "选起点、弧上点和终点", svgPath: "M2 18Q10 -7 22 15M11 4V7", pattern: "ppp"),
      MathToolDef(id: "circumcirclesector", title: "三点扇形", help: "选起点、弧上点和终点", svgPath: "M2 14Q11 -5 22 14L12 19Z", pattern: "ppp"),
      MathToolDef(id: "compass", title: "圆规", help: "前两点确定半径，第三点为圆心", svgPath: "M5 19L12 3L19 19M6 13H18M3 19Q12 23 21 19", pattern: "ppp"),
      MathToolDef(id: "incircle", title: "内切圆", help: "选择三角形的三个顶点", svgPath: "M2 21L12 2L22 21ZM7 16a5 5 0 1 0 10 0a5 5 0 1 0 -10 0", pattern: "ppp"),
      MathToolDef(id: "ellipse", title: "椭圆", help: "选两个焦点和椭圆上一点", svgPath: "M2 12a10 6 0 1 0 20 0a10 6 0 1 0 -20 0M7 11v2M17 11v2", pattern: "ppp"),
      MathToolDef(id: "hyperbola", title: "双曲线", help: "选两个焦点和曲线上一点", svgPath: "M3 2Q16 12 3 22M21 2Q8 12 21 22", pattern: "ppp"),
      MathToolDef(id: "parabola", title: "抛物线", help: "先选焦点，再点准线", svgPath: "M2 3Q12 34 22 3M12 11v2M3 21H21", pattern: "pl"),
      MathToolDef(id: "conic", title: "五点曲线", help: "依次选择五个点", svgPath: "M2 18Q12 -4 22 16M6 9v3M12 6v3M18 9v3", pattern: "ppppp"),
      MathToolDef(id: "circleRadius", title: "定半径圆", help: "输入半径后点圆心", svgPath: "M12 12h9M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M15 8h3", pattern: "p", numericLabel: "半径", defaultValue: 2),
      MathToolDef(id: "fixedSegment", title: "定长线段", help: "输入长度后点起点", svgPath: "M2 15H22M2 11V19M22 11V19M8 8H16", pattern: "p", numericLabel: "长度", defaultValue: 3),
      MathToolDef(id: "fixedAngle", title: "定角", help: "输入角度，选择起始点和顶点", svgPath: "M21 19H3L17 3M12 19Q12 14 9 12M16 7H22M19 4V10", pattern: "pp", numericLabel: "角度 °", defaultValue: 60),
      MathToolDef(id: "regular", title: "正多边形", help: "设置边数后选择相邻两点", svgPath: "M3 9L12 2L21 9L18 21H6Z", pattern: "pp", numericLabel: "边数", defaultValue: 5),
      MathToolDef(id: "many", title: "多边形", help: "连续点选顶点，点首点或完成闭合", svgPath: "M3 19L6 4L16 9L22 18Z", pattern: "p", isMulti: true),
      MathToolDef(id: "chain", title: "折线", help: "逐点选择，再点完成", svgPath: "M2 16L8 6L15 19L22 5", pattern: "p", isMulti: true),
      MathToolDef(id: "fit", title: "拟合直线", help: "点选多个点，再点完成", svgPath: "M2 20L22 4M5 14h2M12 13h2M16 5h2", pattern: "p", isMulti: true),
      MathToolDef(id: "slopeMark", title: "斜率", help: "点选直线或线段", svgPath: "M2 20L21 4V20ZM12 20V12", pattern: "l"),
      MathToolDef(id: "measureArea", title: "面积", help: "点选圆周或多边形", svgPath: "M3 20L10 4L21 20ZM8 17L12 10M13 17L15 14", pattern: "m"),
      MathToolDef(id: "polarLine", title: "极线", help: "先选点，再选圆", svgPath: "M3 12a7 7 0 1 0 14 0a7 7 0 1 0 -14 0M19 2V22", pattern: "pc"),
      MathToolDef(id: "inverse", title: "反演", help: "选点，再选反演圆", svgPath: "M2 12H22M3 12a7 7 0 1 0 14 0a7 7 0 1 0 -14 0M21 10V14", pattern: "pc"),
      MathToolDef(id: "centerPoint", title: "圆心", help: "点选圆周提取圆心", svgPath: "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M10 12H14M12 10V14", pattern: "c"),
      MathToolDef(id: "contact", title: "圆切线", help: "先选圆上或圆外的点，再选圆", svgPath: "M2 7H22M5 14a7 7 0 1 0 14 0a7 7 0 1 0 -14 0", pattern: "pc"),
      MathToolDef(id: "reflect", title: "轴对称", help: "先选点，再选对称轴直线", svgPath: "M12 3V21M4 8L9 12L4 16ZM20 8L15 12L20 16Z", pattern: "pl"),
      MathToolDef(id: "mirrorPoint", title: "中心对称", help: "先选点，再选对称中心", svgPath: "M4 18L20 6M10 12a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M3 17a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M17 5a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", pattern: "pp"),
      MathToolDef(id: "rotateTool", title: "旋转", help: "设置角度后，先选点，再选旋转中心", svgPath: "M12 12m-2 0a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M18 12A6 6 0 1 0 12 6M12 3L15 6L12 9", pattern: "pp", numericLabel: "角度 °", defaultValue: 90),
      MathToolDef(id: "scaleTool", title: "位似", help: "设置比例后，先选点，再选位似中心", svgPath: "M4 20L20 4M14 4H20V10M8 16a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", pattern: "pp", numericLabel: "比例", defaultValue: 2),
      MathToolDef(id: "locus", title: "动态轨迹", help: "先选从动点 Q，再选路径上的主动点 P", svgPath: "M3 17C7 5 17 5 21 17M5 17a2 2 0 1 0 4 0a2 2 0 1 0 -4 0M15 17a2 2 0 1 0 4 0a2 2 0 1 0 -4 0", pattern: "pp"),
      MathToolDef(id: "remove", title: "删除", help: "点选要删除的对象，相关构造也会删除", svgPath: "M3 6H21M6 6L7 21H17L18 6M9 6V3H15V6M10 10V17M14 10V17", pattern: ""),
    ]

    static let toolByID: [String: MathToolDef] = Dictionary(uniqueKeysWithValues: tools.map { ($0.id, $0) })

    static let groups: [MathToolGroup] = [
      MathToolGroup(name: "基本工具", ids: ["move", "point", "intersection", "segment", "line", "circle"], extra: false),
      MathToolGroup(name: "编辑与标注", ids: ["select", "remove", "noteText", "pen"], extra: false),
      MathToolGroup(name: "度量", ids: ["angle", "distance", "measureArea", "slopeMark", "fixedAngle"], extra: false),
      MathToolGroup(name: "作图", ids: ["midpoint", "perpendicular", "normalBisector", "parallel", "bisector", "contact"], extra: false),
      MathToolGroup(name: "直线与向量", ids: ["segment", "line", "ray", "arrow", "fixedSegment", "fit"], extra: false),
      MathToolGroup(name: "圆与多边形", ids: ["circle", "circleRadius", "semicircle", "polygon", "many", "regular"], extra: false),
      MathToolGroup(name: "更多圆与弧", ids: ["compass", "circumcircle", "incircle", "arc", "sector", "circumcirclearc", "circumcirclesector", "centerPoint"], extra: true),
      MathToolGroup(name: "圆锥曲线", ids: ["ellipse", "hyperbola", "parabola", "conic"], extra: true),
      MathToolGroup(name: "变换与轨迹", ids: ["reflect", "mirrorPoint", "rotateTool", "scaleTool", "locus"], extra: true),
      MathToolGroup(name: "高级构造与折线", ids: ["vectorFrom", "chain", "polarLine", "inverse"], extra: true),
    ]

    static let snippets: [MathSnippet] = [
      MathSnippet(title: "二次函数", tag: "ax²+bx+c", snippet: "f(x)=a x²+b x+c"),
      MathSnippet(title: "函数动点", tag: "P=(a,f(a))", snippet: "P=(a,f(a))"),
      MathSnippet(title: "水平参数线", tag: "l: y=h", snippet: "l: y=h"),
      MathSnippet(title: "动态切线", tag: "Tangent(P,f)", snippet: "Tangent(P,f)"),
      MathSnippet(title: "动态积分", tag: "Integral(...)", snippet: "Integral(f,0,x(P))"),
      MathSnippet(title: "抛物线不等式", tag: "y > x²", snippet: "y>x²"),
      MathSnippet(title: "圆盘不等式", tag: "x²+y² < 9", snippet: "x²+y²<9"),
      MathSnippet(title: "分段函数", tag: "If(x<0,...)", snippet: "If(x<0,-x,x²)"),
      MathSnippet(title: "区间函数", tag: "[-π, π]", snippet: "Function(sin(x),-π,π)"),
      MathSnippet(title: "隐式圆方程", tag: "x²+y²=9", snippet: "x²+y²=9"),
      MathSnippet(title: "极坐标曲线", tag: "Polar(...)", snippet: "Polar(2cos(3t),0,2π)"),
      MathSnippet(title: "参数方程", tag: "Curve(...)", snippet: "Curve(3cos(t),2sin(t),t,0,2π)"),
      MathSnippet(title: "动态轨迹", tag: "Locus(Q,P)", snippet: "Locus(Q,P)"),
      MathSnippet(title: "锥线焦点", tag: "Focus(c)", snippet: "Focus(c)"),
      MathSnippet(title: "坐标点", tag: "(2, 3)", snippet: "(2,3)"),
    ]

    static let calculusDemos: [MathDemoTemplate] = [
      MathDemoTemplate(id: "calculus", title: "函数分析", tag: "零点·切线·积分", curves: ["a x²-1"], nodes: [["root", 0, -1], ["root", 0, 1], ["extreme", 0, 0], ["tangent", 0, 1], ["area", 0, 0, 2]], box: [-6, 4, 6, -4]),
      MathDemoTemplate(id: "rose", title: "隐式与极坐标", tag: "曲线·玫瑰线", curves: ["x²+y²=9", "Curve(2cos(t),sin(t),t,0,2π)", "Polar(2cos(3t),0,2π)"], nodes: [], box: [-6, 4, 6, -4]),
      MathDemoTemplate(id: "piece", title: "分段与复合", tag: "If·区间", curves: ["f(x)=If(x<0,-x,x²)", "g(x)=Function(f(x)-2,-4,2)"], nodes: [], box: [-6, 4, 6, -4]),
      MathDemoTemplate(id: "parabola", title: "二次函数", tag: "三参滑块", curves: ["a x²+b x+c"], nodes: [], box: [-6, 4, 6, -4]),
      MathDemoTemplate(id: "trig", title: "三角函数", tag: "a·sin(bx+c)", curves: ["a sin(b x+c)"], nodes: [], box: [-6, 4, 6, -4]),
      MathDemoTemplate(id: "tangent", title: "动态切线", tag: "参数联动", curves: ["x²", "2a x-a²"], nodes: [], box: [-6, 4, 6, -4]),
    ]

    static let geometryDemos: [MathDemoTemplate] = [
      MathDemoTemplate(id: "motion", title: "动点与轨迹", tag: "圆周动画", curves: [], nodes: [["point", 0, 0], ["point", 3, 0], ["circle", 0, 1], ["glider", 2, -1, 0.18], ["segment", 0, 3], ["midpoint", 0, 3]], box: [-6, 4, 6, -4]),
      MathDemoTemplate(id: "locusDemo", title: "动态轨迹 Locus", tag: "持久化重算", curves: [], nodes: [["point", 0, 0], ["point", 2, 0], ["circle", 0, 1], ["glider", 2, -1, 0.15], ["midpoint", 1, 3], ["segment", 1, 3], ["locus", 4, 3]], box: [-5, 4, 7, -4]),
      MathDemoTemplate(id: "conicLab", title: "圆锥曲线实验室", tag: "交点·焦点·切线", curves: [], nodes: [["point", -3, 0], ["point", 3, 0], ["point", 0, 4], ["ellipse", 0, 1, 2], ["point", 0, 0], ["circleRadius", 4, 20.0.squareRoot()], ["intersection", 3, 5, 0], ["intersection", 3, 5, 1], ["intersection", 3, 5, 2], ["intersection", 3, 5, 3], ["conicFocus", 3, 0], ["conicFocus", 3, 1], ["point", 0, 8], ["contactPoint", 12, 3, -1], ["contactLine", 13, 3], ["contactPoint", 12, 3, 1], ["contactLine", 15, 3]], box: [-8, 6, 8, -6]),
      MathDemoTemplate(id: "ineqDemo", title: "二元不等式规划", tag: "区域着色", curves: ["y > x^2 && y < 4", "x^2 + y^2 <= 9"], nodes: [], box: [-5, 5, 5, -4]),
      MathDemoTemplate(id: "triangle", title: "三角形", tag: "多边形", curves: [], nodes: [["point", -3, -2], ["point", 3, -2], ["point", 1, 2], ["polygon", 0, 1, 2]], box: [-6, 4, 6, -4]),
      MathDemoTemplate(id: "circle", title: "圆与半径", tag: "尺规基础", curves: [], nodes: [["point", 0, 0], ["point", 2, 0], ["circle", 0, 1], ["segment", 0, 1]], box: [-6, 4, 6, -4]),
    ]

    static let quickSwatches = ["#0f172a", "#1d4ed8", "#dc2626", "#059669", "#7c3aed", "#d97706"]
    static let paletteColors = [
      "#0f172a", "#475569", "#94a3b8", "#2563eb", "#0284c7", "#0891b2",
      "#0d9488", "#16a34a", "#65a30d", "#ca8a04", "#d97706", "#ea580c",
      "#dc2626", "#e11d48", "#db2777", "#9333ea", "#7c3aed", "#4f46e5",
      "#1d4ed8", "#15803d", "#b45309", "#be123c", "#6d28d9", "#334155",
    ]

    static let keypadTabs: [[MathKeypadItem]] = [
      // 123
      [
        MathKeypadItem(label: "x", token: "x", role: "var", wide: false),
        MathKeypadItem(label: "y", token: "y", role: "var", wide: false),
        MathKeypadItem(label: "π", token: "π", role: "var", wide: false),
        MathKeypadItem(label: "7", token: "7", role: "num", wide: false),
        MathKeypadItem(label: "8", token: "8", role: "num", wide: false),
        MathKeypadItem(label: "9", token: "9", role: "num", wide: false),
        MathKeypadItem(label: "x²", token: "^2", role: "fn", wide: false),
        MathKeypadItem(label: "xⁿ", token: "^", role: "fn", wide: false),
        MathKeypadItem(label: "√", token: "sqrt()", role: "fn", wide: false),
        MathKeypadItem(label: "4", token: "4", role: "num", wide: false),
        MathKeypadItem(label: "5", token: "5", role: "num", wide: false),
        MathKeypadItem(label: "6", token: "6", role: "num", wide: false),
        MathKeypadItem(label: "|x|", token: "abs()", role: "fn", wide: false),
        MathKeypadItem(label: "(", token: "(", role: "op", wide: false),
        MathKeypadItem(label: ")", token: ")", role: "op", wide: false),
        MathKeypadItem(label: "1", token: "1", role: "num", wide: false),
        MathKeypadItem(label: "2", token: "2", role: "num", wide: false),
        MathKeypadItem(label: "3", token: "3", role: "num", wide: false),
        MathKeypadItem(label: "+", token: "+", role: "op", wide: false),
        MathKeypadItem(label: "−", token: "-", role: "op", wide: false),
        MathKeypadItem(label: "×", token: "*", role: "op", wide: false),
        MathKeypadItem(label: "0", token: "0", role: "num", wide: false),
        MathKeypadItem(label: ".", token: ".", role: "num", wide: false),
        MathKeypadItem(label: "÷", token: "/", role: "op", wide: false),
        MathKeypadItem(label: "=", token: "=", role: "op", wide: false),
        MathKeypadItem(label: ",", token: ",", role: "op", wide: false),
        MathKeypadItem(label: "←", token: "LEFT", role: "op", wide: false),
        MathKeypadItem(label: "→", token: "RIGHT", role: "op", wide: false),
        MathKeypadItem(label: "⌫", token: "BKSP", role: "op", wide: false),
        MathKeypadItem(label: "↵", token: "ENTER", role: "primary", wide: false),
      ],
      // f(x)
      [
        MathKeypadItem(label: "sin", token: "sin()", role: "fn", wide: false),
        MathKeypadItem(label: "cos", token: "cos()", role: "fn", wide: false),
        MathKeypadItem(label: "tan", token: "tan()", role: "fn", wide: false),
        MathKeypadItem(label: "asin", token: "asin()", role: "fn", wide: false),
        MathKeypadItem(label: "acos", token: "acos()", role: "fn", wide: false),
        MathKeypadItem(label: "atan", token: "atan()", role: "fn", wide: false),
        MathKeypadItem(label: "ln", token: "ln()", role: "fn", wide: false),
        MathKeypadItem(label: "log", token: "log()", role: "fn", wide: false),
        MathKeypadItem(label: "eˣ", token: "exp()", role: "fn", wide: false),
        MathKeypadItem(label: "10ˣ", token: "10^()", role: "fn", wide: false),
        MathKeypadItem(label: "√", token: "sqrt()", role: "fn", wide: false),
        MathKeypadItem(label: "∛", token: "^(1/3)", role: "fn", wide: false),
        MathKeypadItem(label: "abs", token: "abs()", role: "fn", wide: false),
        MathKeypadItem(label: "floor", token: "floor()", role: "fn", wide: false),
        MathKeypadItem(label: "ceil", token: "ceil()", role: "fn", wide: false),
        MathKeypadItem(label: "round", token: "round()", role: "fn", wide: false),
        MathKeypadItem(label: "f′(x)", token: "Derivative()", role: "fn", wide: false),
        MathKeypadItem(label: "点", token: "(,)", role: "fn", wide: false),
        MathKeypadItem(label: "分段 If", token: "If(,,)", role: "fn", wide: true),
        MathKeypadItem(label: "区间 Func", token: "Function(,,)", role: "fn", wide: true),
        MathKeypadItem(label: "参数 Curve", token: "Curve(,,t,0,2π)", role: "fn", wide: true),
        MathKeypadItem(label: "极坐标 Polar", token: "Polar(,0,2π)", role: "fn", wide: true),
        MathKeypadItem(label: "←", token: "LEFT", role: "op", wide: false),
        MathKeypadItem(label: "⌫", token: "BKSP", role: "op", wide: false),
        MathKeypadItem(label: "↵", token: "ENTER", role: "primary", wide: false),
      ],
      // ABC
      [
        MathKeypadItem(label: "a", token: "a", role: "var", wide: false),
        MathKeypadItem(label: "b", token: "b", role: "var", wide: false),
        MathKeypadItem(label: "c", token: "c", role: "var", wide: false),
        MathKeypadItem(label: "d", token: "d", role: "var", wide: false),
        MathKeypadItem(label: "e", token: "e", role: "var", wide: false),
        MathKeypadItem(label: "f", token: "f", role: "var", wide: false),
        MathKeypadItem(label: "g", token: "g", role: "var", wide: false),
        MathKeypadItem(label: "h", token: "h", role: "var", wide: false),
        MathKeypadItem(label: "k", token: "k", role: "var", wide: false),
        MathKeypadItem(label: "m", token: "m", role: "var", wide: false),
        MathKeypadItem(label: "n", token: "n", role: "var", wide: false),
        MathKeypadItem(label: "p", token: "p", role: "var", wide: false),
        MathKeypadItem(label: "q", token: "q", role: "var", wide: false),
        MathKeypadItem(label: "r", token: "r", role: "var", wide: false),
        MathKeypadItem(label: "s", token: "s", role: "var", wide: false),
        MathKeypadItem(label: "t", token: "t", role: "var", wide: false),
        MathKeypadItem(label: "u", token: "u", role: "var", wide: false),
        MathKeypadItem(label: "v", token: "v", role: "var", wide: false),
        MathKeypadItem(label: "w", token: "w", role: "var", wide: false),
        MathKeypadItem(label: "x", token: "x", role: "var", wide: false),
        MathKeypadItem(label: "y", token: "y", role: "var", wide: false),
        MathKeypadItem(label: "z", token: "z", role: "var", wide: false),
        MathKeypadItem(label: "f(x)", token: "f(x)=", role: "fn", wide: false),
        MathKeypadItem(label: "g(x)", token: "g(x)=", role: "fn", wide: false),
        MathKeypadItem(label: "(", token: "(", role: "op", wide: false),
        MathKeypadItem(label: ")", token: ")", role: "op", wide: false),
        MathKeypadItem(label: "=", token: "=", role: "op", wide: false),
        MathKeypadItem(label: ",", token: ",", role: "op", wide: false),
        MathKeypadItem(label: "⌫", token: "BKSP", role: "op", wide: false),
        MathKeypadItem(label: "↵", token: "ENTER", role: "primary", wide: false),
      ],
      // #&¬
      [
        MathKeypadItem(label: "<", token: "<", role: "op", wide: false),
        MathKeypadItem(label: ">", token: ">", role: "op", wide: false),
        MathKeypadItem(label: "≤", token: "<=", role: "op", wide: false),
        MathKeypadItem(label: "≥", token: ">=", role: "op", wide: false),
        MathKeypadItem(label: "≠", token: "!=", role: "op", wide: false),
        MathKeypadItem(label: "=", token: "=", role: "op", wide: false),
        MathKeypadItem(label: "π", token: "π", role: "var", wide: false),
        MathKeypadItem(label: "e", token: "e", role: "var", wide: false),
        MathKeypadItem(label: "²", token: "^2", role: "fn", wide: false),
        MathKeypadItem(label: "³", token: "^3", role: "fn", wide: false),
        MathKeypadItem(label: "^", token: "^", role: "fn", wide: false),
        MathKeypadItem(label: "√", token: "sqrt()", role: "fn", wide: false),
        MathKeypadItem(label: "|x|", token: "abs()", role: "fn", wide: false),
        MathKeypadItem(label: "(", token: "(", role: "op", wide: false),
        MathKeypadItem(label: ")", token: ")", role: "op", wide: false),
        MathKeypadItem(label: "[", token: "[", role: "op", wide: false),
        MathKeypadItem(label: "]", token: "]", role: "op", wide: false),
        MathKeypadItem(label: ",", token: ",", role: "op", wide: false),
        MathKeypadItem(label: "sin", token: "sin()", role: "fn", wide: false),
        MathKeypadItem(label: "cos", token: "cos()", role: "fn", wide: false),
        MathKeypadItem(label: "tan", token: "tan()", role: "fn", wide: false),
        MathKeypadItem(label: "ln", token: "ln()", role: "fn", wide: false),
        MathKeypadItem(label: "abs", token: "abs()", role: "fn", wide: false),
        MathKeypadItem(label: "exp", token: "exp()", role: "fn", wide: false),
        MathKeypadItem(label: "+", token: "+", role: "op", wide: false),
        MathKeypadItem(label: "−", token: "-", role: "op", wide: false),
        MathKeypadItem(label: "×", token: "*", role: "op", wide: false),
        MathKeypadItem(label: "÷", token: "/", role: "op", wide: false),
        MathKeypadItem(label: "⌫", token: "BKSP", role: "op", wide: false),
        MathKeypadItem(label: "↵", token: "ENTER", role: "primary", wide: false),
      ],
    ]
  }

  /// Lightweight SVG `d` path renderer producing crisp vector template images in a 24x24 viewBox.
  enum MathSVGIcon {
    private static var cache: [String: UIImage] = [:]

    static func image(path d: String, size: CGFloat = 22, lineWidth: CGFloat = 1.65) -> UIImage {
      let key = "\(d)|\(size)|\(lineWidth)"
      if let hit = cache[key] { return hit }
      let img = UIGraphicsImageRenderer(size: CGSize(width: size, height: size)).image { ctx in
        let c = ctx.cgContext
        let scale = size / 24.0
        c.scaleBy(x: scale, y: scale)
        c.setStrokeColor(UIColor.black.cgColor)
        c.setLineWidth(lineWidth)
        c.setLineCap(.round)
        c.setLineJoin(.round)
        c.addPath(cgPath(from: d))
        c.strokePath()
      }.withRenderingMode(.alwaysTemplate)
      cache[key] = img
      return img
    }

    static func dot(color: UIColor, filled: Bool, size: CGFloat = 15) -> UIImage {
      UIGraphicsImageRenderer(size: CGSize(width: size, height: size)).image { ctx in
        let c = ctx.cgContext
        let inset: CGFloat = 1.8
        let rect = CGRect(x: inset, y: inset, width: size - inset * 2, height: size - inset * 2)
        if filled {
          c.setFillColor(color.withAlphaComponent(0.75).cgColor)
          c.fillEllipse(in: rect)
        }
        c.setStrokeColor(color.cgColor)
        c.setLineWidth(1.8)
        c.strokeEllipse(in: rect)
      }.withRenderingMode(.alwaysOriginal)
    }

    static func brandLogo(accent: UIColor) -> UIImage {
      UIGraphicsImageRenderer(size: CGSize(width: 24, height: 24)).image { _ in
        accent.setFill()
        UIBezierPath(roundedRect: CGRect(x: 0, y: 0, width: 24, height: 24), cornerRadius: 6).fill()
        UIColor.white.setStroke()
        let path = UIBezierPath()
        path.move(to: CGPoint(x: 12, y: 5.5))
        path.addLine(to: CGPoint(x: 19, y: 17.5))
        path.addLine(to: CGPoint(x: 5, y: 17.5))
        path.close()
        path.lineWidth = 1.8
        path.lineJoinStyle = .round
        path.stroke()
      }.withRenderingMode(.alwaysOriginal)
    }

    // Named utility icons (avoiding unregistered SF Symbols)
    static let grid = "M3 9h18M3 15h18M9 3v18M15 3v18M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2H5a2 2 0 0 1 -2 -2V5a2 2 0 0 1 2 -2Z"
    static let axes = "M12 19V5M9 8l3-3 3 3M5 12h14M16 9l3 3-3 3"
    static let fitAll = "M4 9V4h5M20 9V4h-5M4 15v5h5M20 15v5h-5"
    static let enterKey = "M9 10l-5 5 5 5M20 4v7a4 4 0 0 1 -4 4H4"
    static let toolsTab = "M4 14a5 5 0 1 0 10 0a5 5 0 1 0 -10 0M14.5 5l6 11h-12z"
    static let algebraTab = "M6 3h12a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2H6a2 2 0 0 1 -2 -2V5a2 2 0 0 1 2 -2ZM8 7h8M8 11h2M14 11h2M8 15h2M14 15h2"
    static let sidebarRight = "M5 3h14a2 2 0 0 1 2 2v14a2 2 0 0 1 -2 2H5a2 2 0 0 1 -2 -2V5a2 2 0 0 1 2 -2ZM15 3v18"
    static let minusCircle = "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M8 12h8"
    static let plusCircle = "M3 12a9 9 0 1 0 18 0a9 9 0 1 0 -18 0M8 12h8M12 8v8"

    static func colorFromHex(_ hex: String) -> UIColor {
      let clean = hex.trimmingCharacters(in: .whitespaces).replacingOccurrences(of: "#", with: "")
      guard clean.count == 6, let rgb = Int(clean, radix: 16) else { return .systemBlue }
      return UIColor(
        red: CGFloat((rgb >> 16) & 0xff) / 255.0,
        green: CGFloat((rgb >> 8) & 0xff) / 255.0,
        blue: CGFloat(rgb & 0xff) / 255.0,
        alpha: 1.0)
    }

    private static func cgPath(from d: String) -> CGPath {
      let path = CGMutablePath()
      let chars = Array(d.utf8)
      var i = 0
      func skipSep() {
        while i < chars.count {
          let b = chars[i]
          if b == 32 || b == 44 || b == 9 || b == 10 || b == 13 { i += 1 } else { break }
        }
      }
      func isCmd(_ b: UInt8) -> Bool {
        (b >= 65 && b <= 90 && b != 69) || (b >= 97 && b <= 122 && b != 101)
      }
      func readNum() -> CGFloat? {
        skipSep()
        guard i < chars.count, !isCmd(chars[i]) else { return nil }
        let start = i
        if chars[i] == 45 || chars[i] == 43 { i += 1 }
        var seenDot = false
        while i < chars.count {
          let b = chars[i]
          if b >= 48 && b <= 57 { i += 1 }
          else if b == 46 && !seenDot { seenDot = true; i += 1 }
          else { break }
        }
        guard i > start, let s = String(bytes: chars[start..<i], encoding: .ascii), let v = Double(s) else {
          return nil
        }
        return CGFloat(v)
      }
      func readFlag() -> CGFloat? {
        skipSep()
        guard i < chars.count else { return nil }
        let b = chars[i]
        if b == 48 { i += 1; return 0 }
        if b == 49 { i += 1; return 1 }
        return nil
      }
      var cmd: UInt8 = 0
      var cur = CGPoint.zero
      var startPt = CGPoint.zero
      while i < chars.count {
        skipSep()
        guard i < chars.count else { break }
        if isCmd(chars[i]) {
          cmd = chars[i]
          i += 1
        }
        switch cmd {
        case 77, 109:  // M, m
          guard let x = readNum(), let y = readNum() else { break }
          let p = cmd == 77 ? CGPoint(x: x, y: y) : CGPoint(x: cur.x + x, y: cur.y + y)
          path.move(to: p)
          cur = p
          startPt = p
          cmd = cmd == 77 ? 76 : 108  // implicit lineto
        case 76, 108:  // L, l
          guard let x = readNum(), let y = readNum() else { break }
          let p = cmd == 76 ? CGPoint(x: x, y: y) : CGPoint(x: cur.x + x, y: cur.y + y)
          path.addLine(to: p)
          cur = p
        case 72, 104:  // H, h
          guard let x = readNum() else { break }
          let p = CGPoint(x: cmd == 72 ? x : cur.x + x, y: cur.y)
          path.addLine(to: p)
          cur = p
        case 86, 118:  // V, v
          guard let y = readNum() else { break }
          let p = CGPoint(x: cur.x, y: cmd == 86 ? y : cur.y + y)
          path.addLine(to: p)
          cur = p
        case 81, 113:  // Q, q
          guard let cx = readNum(), let cy = readNum(), let x = readNum(), let y = readNum() else { break }
          let ctrl = cmd == 81 ? CGPoint(x: cx, y: cy) : CGPoint(x: cur.x + cx, y: cur.y + cy)
          let end = cmd == 81 ? CGPoint(x: x, y: y) : CGPoint(x: cur.x + x, y: cur.y + y)
          path.addQuadCurve(to: end, control: ctrl)
          cur = end
        case 67, 99:  // C, c
          guard let x1 = readNum(), let y1 = readNum(), let x2 = readNum(), let y2 = readNum(), let x = readNum(), let y = readNum() else { break }
          let c1 = cmd == 67 ? CGPoint(x: x1, y: y1) : CGPoint(x: cur.x + x1, y: cur.y + y1)
          let c2 = cmd == 67 ? CGPoint(x: x2, y: y2) : CGPoint(x: cur.x + x2, y: cur.y + y2)
          let end = cmd == 67 ? CGPoint(x: x, y: y) : CGPoint(x: cur.x + x, y: cur.y + y)
          path.addCurve(to: end, control1: c1, control2: c2)
          cur = end
        case 65, 97:  // A, a
          guard let rxRaw = readNum(), let ryRaw = readNum(), let rot = readNum(),
            let largeArc = readFlag(), let sweep = readFlag(),
            let exRaw = readNum(), let eyRaw = readNum()
          else { break }
          let end = cmd == 65 ? CGPoint(x: exRaw, y: eyRaw) : CGPoint(x: cur.x + exRaw, y: cur.y + eyRaw)
          appendSvgArc(to: path, from: cur, to: end, rx: rxRaw, ry: ryRaw, rotDeg: rot, largeArc: largeArc != 0, sweep: sweep != 0)
          cur = end
        case 90, 122:  // Z, z
          path.closeSubpath()
          cur = startPt
        default:
          i += 1
        }
      }
      return path
    }

    private static func appendSvgArc(
      to path: CGMutablePath, from p1: CGPoint, to p2: CGPoint,
      rx rxIn: CGFloat, ry ryIn: CGFloat, rotDeg: CGFloat, largeArc: Bool, sweep: Bool
    ) {
      var rx = abs(rxIn)
      var ry = abs(ryIn)
      if rx < 1e-6 || ry < 1e-6 || (p1.x == p2.x && p1.y == p2.y) {
        path.addLine(to: p2)
        return
      }
      let phi = rotDeg * .pi / 180.0
      let cosP = cos(phi), sinP = sin(phi)
      let dx = (p1.x - p2.x) * 0.5, dy = (p1.y - p2.y) * 0.5
      let x1p = cosP * dx + sinP * dy
      let y1p = -sinP * dx + cosP * dy
      let lam = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry)
      if lam > 1 { let s = sqrt(lam); rx *= s; ry *= s }
      let rx2 = rx * rx, ry2 = ry * ry, x1p2 = x1p * x1p, y1p2 = y1p * y1p
      let num = max(0, rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2)
      let den = max(1e-12, rx2 * y1p2 + ry2 * x1p2)
      let sign: CGFloat = (largeArc == sweep) ? -1 : 1
      let coef = sign * sqrt(num / den)
      let cxp = coef * (rx * y1p / ry)
      let cyp = coef * (-ry * x1p / rx)
      let cx = cosP * cxp - sinP * cyp + (p1.x + p2.x) * 0.5
      let cy = sinP * cxp + cosP * cyp + (p1.y + p2.y) * 0.5
      let u = CGPoint(x: (x1p - cxp) / rx, y: (y1p - cyp) / ry)
      let v = CGPoint(x: (-x1p - cxp) / rx, y: (-y1p - cyp) / ry)
      let startA = atan2(u.y, u.x)
      var deltaA = atan2(u.x * v.y - u.y * v.x, u.x * v.x + u.y * v.y)
      if !sweep && deltaA > 0 { deltaA -= 2 * .pi }
      else if sweep && deltaA < 0 { deltaA += 2 * .pi }
      let steps = max(8, Int(ceil(abs(deltaA) / (.pi / 12))))
      for j in 1...steps {
        let t = startA + deltaA * CGFloat(j) / CGFloat(steps)
        let lx = rx * cos(t), ly = ry * sin(t)
        path.addLine(to: CGPoint(x: cosP * lx - sinP * ly + cx, y: sinP * lx + cosP * ly + cy))
      }
    }
  }
