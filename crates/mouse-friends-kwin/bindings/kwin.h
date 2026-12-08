// SPDX-License-Identifier: GPL-2.0-or-later
// C ABI for KDE/Qt system types. Application policy lives in the Rust crate.
#pragma once
#include <cstddef>
#include <cstdint>
extern "C" {
struct BeePoint {double x,y;};
struct BeeRect {double x,y,width,height;};
struct BeeRaster {const uint32_t *pixels;size_t length;uint32_t width,height;double xhot,yhot;const char *name;uint64_t source;int kind;bool blank;};
struct BeeWindow {uint64_t handle;const char *id,*title,*caption,*resourceClass,*resourceName,*desktopFile;int64_t pid;BeeRect frame,client;bool active,minimized,hidden,deleted,fullscreen;};
using RasterCallback=void(*)(void *,const BeeRaster *);
using WindowCallback=void(*)(void *,const BeeWindow *);
using DeviceCallback=void(*)(void *,uint64_t,const char *,bool);
void *bee_platform_new(void *);
void bee_platform_start(void *);
void bee_platform_free(void *);
void bee_platform_event(void *,int,uint64_t,double,double);
bool bee_platform_motion(void *,uint64_t,double,double,double,double,uint64_t);
bool bee_platform_key(void *,int,bool);
char *bee_platform_request(void *,const char *);
void bee_platform_string_free(char *);
bool bee_bind_bus(void *,bool,const char *,const char *);
void bee_bind_emit(void *,const char *);
void bee_bind_emit_cursor(void *,const uint8_t *,size_t,const char *);
void bee_bind_timer(void *,int,int,bool,bool);
BeePoint bee_bind_position();
uint64_t bee_bind_current_source();
bool bee_bind_locked();
bool bee_bind_constrained();
uint32_t bee_bind_buttons();
bool bee_bind_hidden();
void bee_bind_cursor_read(void *,uint64_t,void *,RasterCallback);
void bee_bind_theme_read(void *,const char *,size_t,void *,RasterCallback);
void bee_bind_source_watch(void *,uint64_t);
bool bee_bind_source_set(void *,uint64_t);
uint64_t bee_bind_shape_new(void *,const char *,const char *,const char *);
void bee_bind_shape_notify(void *,uint64_t);
void bee_bind_windows(void *,void *,WindowCallback);
bool bee_bind_window_activate(void *,uint64_t);
void bee_bind_devices(void *,void *,DeviceCallback);
bool bee_bind_intercept(void *,uint64_t,bool);
void bee_bind_motion(void *,uint64_t,double,double,double,double,uint64_t);
BeeRect bee_bind_output_at(double,double);
void bee_bind_warp(double,double);
void bee_bind_hide(bool);
bool bee_bind_shortcut(void *,const char *,const char *);
void bee_bind_rotate(const uint32_t *,uint32_t,uint32_t,double,double,double,void *,RasterCallback);
void bee_bind_scale(const uint32_t *,uint32_t,uint32_t,uint32_t,uint32_t,void *,RasterCallback);
}
