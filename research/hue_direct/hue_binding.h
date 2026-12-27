#ifndef CAVE_HUE_BINDING_H
#define CAVE_HUE_BINDING_H
#include <stdint.h>
/* An owner-provisioned binding, never an authorization or trust receipt. */
typedef struct {
 uint8_t ip[4],prefix;
 char hostname[254],light_id[37],device_id[37],zigbee_id[37];
} CaveHueBinding;
int cave_hue_binding_load_at(int dirfd,CaveHueBinding *out);
#ifdef CAVE_HUE_BINDING_TEST
void cave_hue_binding_test_hook(void (*fn)(int));
#endif
#endif
