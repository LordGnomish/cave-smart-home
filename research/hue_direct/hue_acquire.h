#ifndef CAVE_HUE_ACQUIRE_H
#define CAVE_HUE_ACQUIRE_H
#include "hue_wire.h"
typedef struct {
 uint8_t ip[4],prefix;
 const char *hostname,*light_id,*device_id,*zigbee_id,*ca_file,*empty_ca_dir;
 int key_dir_fd;
} CaveHueReadBinding;
/* Conservative observation monotonic interval around all three GETs. This is
 * not a signed receipt or authority to actuate. Clock belongs to this process. */
typedef struct { uint64_t started_ms,completed_ms; CaveHueWireStatus status; } CaveHueAcquisition;
int cave_hue_acquire_at(const CaveHueReadBinding *binding,CaveHueAcquisition *out);
#ifdef CAVE_HUE_FIXTURE_TEST
int cave_hue_acquire_fixture(const CaveHueReadBinding *binding,CaveHueAcquisition *out);
#endif
#endif
