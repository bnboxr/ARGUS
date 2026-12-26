#pragma once
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif
/* All component calls run on the thread of the current native frame. */
/* The caller owns an aligned premultiplied BGRA8 buffer until end().
   Call drawing functions only between begin() and end() on this thread. */
int arg_surface_begin(uint8_t* bgra,size_t capacity,int w,int h,int stride,float seconds);
int arg_surface_end(void);
void arg_route(double x,double y,double u,double v,int selected,double phase);
void arg_effects(int style);
void arg_panel(double x,double y,double w,double h,double radius,int kind,int wave);
void arg_rect(double x,double y,double w,double h,double r,unsigned color,double alpha,double stroke);
void arg_line(double x,double y,double xx,double yy,unsigned color,double alpha,double width);
void arg_clip(double x,double y,double w,double h);
void arg_pop(void);
double arg_text(double x,double y,const char* text,double size,int style,unsigned color,double max_width);
void arg_rgba(double x,double y,double w,double h,const uint8_t* src,int iw,int ih);
int arg_pdf(const unsigned char* input,size_t length,int page,unsigned char* output,int w,int h);
#ifdef __cplusplus
}
#endif

/* Office. UTF-8 strings are borrowed for one synchronous call. The hit
   rectangles are returned in caller coordinates. One circular table, up to 24 seats.
   Flags 1 selected, 2 reading, 4 producing tokens, 8 verifying.
   Options 1 economy, 2 reduce motion, 4 close-up of one station.
   8 retain thread-local idle tiles. Call arg_studio_release when leaving the view.
   Each peer bit i refers to agent i + 1. Negative pulse means no animation. */
typedef struct ArgusStation {
    const char *path,*status,*code;
    int32_t number,flags,depends;
    uint32_t peers;
    double pulse;
    double desk[4],file[4];
} ArgusStation;
#ifdef __cplusplus
extern "C"
#endif
int arg_studio(double x,double y,double width,double height,ArgusStation *desks,
               size_t count,double seconds,int options);

/* Angle in radians. A positive angle moves the front seat to the right. */
#ifdef __cplusplus
extern "C"
#endif
int arg_round_table(double x,double y,double width,double height,ArgusStation *desks,
               size_t count,double seconds,int options,double rotation);

#ifdef __cplusplus
extern "C"
#endif
void arg_studio_release(void);
