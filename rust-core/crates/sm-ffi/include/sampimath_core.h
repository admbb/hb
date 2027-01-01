#ifndef SAMPIMATH_CORE_H
#define SAMPIMATH_CORE_H

#pragma once

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct SFBytesResult {
    uint8_t *ptr;
    size_t len;
} SFBytesResult;

/* Main-thread sessions. Frame writes at most capacity 32-byte records. */
/* Borrowed UTF-8 is valid only during the synchronous visitor. Do not reenter this session. */
typedef void (*SFLabelVisitor)(void *,const uint8_t *,size_t,double,double,double,uint32_t);
void sf_math_visit_labels(uint64_t,double,double,double,double,double,void *,SFLabelVisitor);
int32_t sf_math_measurements(uint64_t,double *,size_t);
double sf_math_grid_step(double zoom);
uint32_t sf_math_abi_version(void);
uint64_t sf_math_create(void);
uint64_t sf_math_revision(uint64_t handle);
void sf_math_destroy(uint64_t handle);
/* During drag (16), use 43 with polygon slot to enable scale preview (42),
   44 for 15 degree circle steps, or 17 for normal preview. Finish with 18/19. */
int32_t sf_math_apply(uint64_t handle, uint64_t revision, uint32_t op, int32_t slot,
    double x, double y, double u, double v, double radius, const uint8_t *data, uint32_t length);
SFBytesResult sf_math_save(uint64_t handle);
SFBytesResult sf_math_analysis(uint64_t handle, uint32_t slot);
SFBytesResult sf_math_sliders(uint64_t handle);
double sf_math_tick(uint64_t handle, uint64_t revision, double seconds);
int32_t sf_math_object_value(uint64_t handle, uint32_t index, double out[4]);
double sf_math_eval(uint64_t handle, uint32_t slot, double x);
int32_t sf_math_view(uint64_t handle, double out_box[4]);
int32_t sf_math_frame(uint64_t handle, double width, double height, double cx, double cy,
    double zoom, double hx, double hy, double radius, void *records, uint32_t capacity);
int32_t sf_math_deriv_frame(uint64_t handle, uint32_t curve_index, double width, double height,
    double cx, double cy, double zoom, double cursor_x, void *records, uint32_t capacity);
SFBytesResult sf_math_exec(uint64_t handle, uint64_t revision, const uint8_t *json_ptr, uint32_t json_len);
SFBytesResult sf_math_state(uint64_t handle, double left, double top, double right, double bottom);
int32_t sf_math_fills(uint64_t handle, double width, double height, double cx, double cy,
    double zoom, void *vertices, uint32_t capacity);
SFBytesResult sf_math_labels(uint64_t handle, double width, double height, double cx, double cy, double zoom);

const char *sf_core_version(void);
// Return the original res.ptr and res.len together, unchanged, exactly once.
void sf_bytes_free(SFBytesResult res);

#ifdef __cplusplus
}
#endif

#endif /* SAMPIMATH_CORE_H */
