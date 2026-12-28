#ifndef CAVE_HUE_RUNTIME_READ_H
#define CAVE_HUE_RUNTIME_READ_H
#include <stdint.h>
/* Linux local runtime, trusted process owns the inherited protected dirfd.
 * Read only. Packed result 0 means no verified observation.
 * bit0 valid, bits1..5 connected/on_present/on/dimmable/brightness_present,
 * bits8..21 brightness basis points. No public client input accepted here. */
uint64_t cave_hue_runtime_read_packed(uint32_t dirfd);
#ifdef CAVE_HUE_FIXTURE_TEST
uint64_t cave_hue_runtime_fixture_packed(uint32_t dirfd);
#endif
#endif
