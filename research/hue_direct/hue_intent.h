#ifndef CAVE_HUE_INTENT_H
#define CAVE_HUE_INTENT_H
#include <stddef.h>
#include <stdint.h>
/* Pure parsing of a client intent. Does not grant authority or dispatch. */
typedef struct { char request_id[37]; char resource_id[37]; uint8_t desired_on; } CaveHueClientIntent;
int cave_hue_intent_parse(const char *body,size_t length,const char *allowed_id,CaveHueClientIntent *out);
#endif
