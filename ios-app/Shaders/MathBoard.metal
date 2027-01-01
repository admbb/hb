#include "ShaderTypes.h"
static_assert(sizeof(SFMathStroke)==32, "stroke stride");
static_assert(sizeof(SFMathFillVertex)==32, "fill vertex stride");
struct MathOut {
    float4 position [[position]];
    float2 local;
    float length;
    float4 style;
};
struct MathFillOut {
    float4 position [[position]];
    float4 color;
};
vertex MathFillOut mathFillVertex(uint vid [[vertex_id]],
    device const SFMathFillVertex *items [[buffer(0)]], constant float2 &size [[buffer(1)]]) {
    float2 p = items[vid].pos;
    return {float4(p/size*float2(2,-2)+float2(-1,1),0,1), items[vid].color};
}
fragment float4 mathFillFragment(MathFillOut in [[stage_in]]) {
    return float4(in.color.rgb * in.color.a, in.color.a);
}
vertex MathOut mathVertex(uint vid [[vertex_id]], uint iid [[instance_id]],
    device const SFMathStroke *items [[buffer(0)]], constant float2 &size [[buffer(1)]]) {
    float4 ends = items[iid].endpoints;
    float4 style = items[iid].style;
    float2 delta = ends.zw - ends.xy;
    float len = length(delta);
    float2 dir = len > 0 ? delta / len : float2(1,0);
    float pad = abs(style.w) + 1;
    float2 local = float2((vid & 1) ? len+pad : -pad, (vid & 2) ? pad : -pad);
    float2 p = ends.xy + dir * local.x + float2(-dir.y,dir.x)*local.y;
    return {float4(p/size*float2(2,-2)+float2(-1,1),0,1),local,len,style};
}
fragment float4 mathFragment(MathOut in [[stage_in]]) {
    float2 d = in.local - float2(clamp(in.local.x,0.0f,in.length),0);
    float dist = length(d);
    float aa = max(0.15f, fwidth(dist)*0.5f);
    float radius = abs(in.style.w);
    float a = in.style.w < 0
        ? 0.24f * (1 - smoothstep(radius * 0.5f, radius + aa, dist))
        : 1 - smoothstep(radius-aa, radius+aa, dist);
    return float4(in.style.rgb*a,a);
}
