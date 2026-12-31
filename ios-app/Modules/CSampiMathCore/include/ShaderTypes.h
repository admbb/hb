#ifndef SAMPIMATH_SHADER_TYPES_H
#define SAMPIMATH_SHADER_TYPES_H

#pragma once

#ifdef __METAL_VERSION__
#include <metal_stdlib>
using namespace metal;
#define SF_FLOAT2 packed_float2
#define SF_FLOAT4 packed_float4
#else
#include <stdint.h>
typedef struct { float x, y; } sf_float2_t;
typedef struct { float x, y, z, w; } sf_float4_t;
#define SF_FLOAT2 sf_float2_t
#define SF_FLOAT4 sf_float4_t
#endif

typedef struct { SF_FLOAT4 endpoints; SF_FLOAT4 style; } SFMathStroke;
typedef struct { SF_FLOAT2 pos; SF_FLOAT2 _pad; SF_FLOAT4 color; } SFMathFillVertex;

#ifndef __METAL_VERSION__
_Static_assert(sizeof(SFMathStroke) == 32, "stroke stride");
_Static_assert(sizeof(SFMathFillVertex) == 32, "fill vertex stride");
#endif

#endif /* SAMPIMATH_SHADER_TYPES_H */
