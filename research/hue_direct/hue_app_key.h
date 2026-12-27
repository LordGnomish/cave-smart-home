#ifndef CAVE_HUE_APP_KEY_H
#define CAVE_HUE_APP_KEY_H
#include <stddef.h>
#include <stdint.h>
#define CAVE_HUE_KEY_MAX 128u
typedef struct { size_t len; uint8_t bytes[CAVE_HUE_KEY_MAX]; } CaveHueAppKey;
/* dirfd is an independently provisioned owner-only service directory. basename
 * is one fixed leaf name, never a path. No network or log output. */
int cave_hue_app_key_load_at(int dirfd,const char *basename,CaveHueAppKey *out);
void cave_hue_app_key_clear(CaveHueAppKey *out);
#ifdef CAVE_HUE_KEY_TEST
void cave_hue_key_test_hook(void (*fn)(int,const char *));
#endif
#endif
