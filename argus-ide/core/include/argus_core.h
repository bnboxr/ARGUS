#ifndef ARGUS_CORE_H
#define ARGUS_CORE_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

/* ABI 1. No platform types. Keep handles on their owning thread.
   Input/output spans must be valid and disjoint. No retained caller pointers.
   Status functions return 0 on success and a negative value on failure.
   The caller releases each owned handle exactly once. */
typedef struct ArgusDoc ArgusDoc;
typedef struct ArgusMark ArgusMark;
typedef struct { double x, y, width, height; } ArgusRect;
typedef struct { ArgusRect agent, file; double sign, angle; } ArgusLane;
typedef struct { uint64_t step; int32_t after; uint32_t flags; } ArgusState;
enum { ARGUS_PAUSE=1, ARGUS_DONE=2, ARGUS_REVOKED=4, ARGUS_MAX_AGENTS=24 };
uint32_t argus_abi_version(void);

/* Plain UTF-8. Offsets count bytes in normalized LF text. No NUL terminator.
   read returns required size, with no writes if capacity is insufficient. */
ArgusDoc *argus_doc_new(const uint8_t *input, size_t bytes);
void argus_doc_free(ArgusDoc *doc);
int32_t argus_doc_edit(ArgusDoc *doc, size_t start, size_t end,
                       const uint8_t *insert, size_t bytes);
int32_t argus_doc_history(ArgusDoc *doc, int32_t redo);
int32_t argus_doc_read(const ArgusDoc *doc, uint8_t *output, size_t capacity);

/* after is -1 or a smaller zero-based index. ready returns a bit mask.
   The logical map surface is at least 700 by 350 units. */
int32_t argus_ready(const ArgusState *states, size_t count);
int32_t argus_lane(ArgusRect area, size_t count, size_t index, ArgusLane *out);

/* One reusable particle field. Caller owns the contiguous RGBA8 output. */
ArgusMark *argus_mark_new(void);
void argus_mark_free(ArgusMark *field);
int32_t argus_mark_draw(const ArgusMark *field, uint8_t *output, size_t capacity,
                        uint32_t width, uint32_t height, float seconds,
                        float energy, int32_t reply);
#ifdef __cplusplus
}
#endif
#endif
