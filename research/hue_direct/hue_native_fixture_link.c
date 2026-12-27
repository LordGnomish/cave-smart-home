/* Test-only link: alias the one production scalar ABI to the synthetic loopback.
 * This translation unit is never linked into the production reader. */
#define CAVE_HUE_FIXTURE_TEST 1
#define cave_hue_runtime_read_packed cave_hue_runtime_production_unused
#include "hue_direct.c"
#include "hue_acquire.c"
#include "hue_runtime_read.c"
#undef cave_hue_runtime_read_packed
uint64_t cave_hue_runtime_read_packed(uint32_t dirfd){return cave_hue_runtime_fixture_packed(dirfd);}
