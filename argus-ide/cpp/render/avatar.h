#pragma once
#include <stddef.h>
#include <stdint.h>
enum {ARGUS_SHAPES=34,ARGUS_BONES=52};
/* Turns are in radians around the axes x, y and z of the resting body.
   Gaze is right and up in radians. The frame is the focal length in picture
   heights, the camera above the head joint, its distance and a side shift.
   Quality 0 saves work, 1 is normal, 2 draws smooth edges. */
typedef struct ArgusPose {
    float shape[ARGUS_SHAPES];
    float turn[ARGUS_BONES][3];
    float gaze[2],female,frame[4];
    int32_t quality;
} ArgusPose;
#ifdef __cplusplus
extern "C"
#endif
/* Writes premultiplied BGRA8 without a background. */
int arg_avatar(const uint8_t* model,size_t size,uint8_t* bgra,int w,int h,const ArgusPose* pose);
