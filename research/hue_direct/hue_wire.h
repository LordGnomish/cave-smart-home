#ifndef CAVE_HUE_WIRE_H
#define CAVE_HUE_WIRE_H
#include <stddef.h>
#include <stdint.h>
#define CAVE_HUE_WIRE_CAP 32768u
/* A raw document projection. Not a transport, identity, freshness or actuation receipt. */
typedef struct { const char *body; size_t len; } CaveHueWireDoc;
typedef struct {uint8_t connected,on_present,on,dimmable,brightness_present;uint16_t brightness_basis_points;} CaveHueWireStatus;
/* Expected IDs must be separately provisioned; lookup does not prove physical identity.
 * Output is zeroed on every failure, including malformed or mismatched resource data. */
int cave_hue_wire_parse(const CaveHueWireDoc docs[3],const char *light_id,const char *device_id,const char *zigbee_id,CaveHueWireStatus *out);
#endif
