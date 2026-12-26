#pragma once
#include "ggml-backend.h"
#include <cstdint>
// How much of a model goes to the video card.
struct Share {ggml_backend_dev_t device=nullptr;int layers=0,blocks=0;};
Share gpu_share(const char* path,uint64_t size);
