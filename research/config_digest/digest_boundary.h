#ifndef CAVE_DIGEST_BOUNDARY_H
#define CAVE_DIGEST_BOUNDARY_H
#include <stddef.h>
#include <stdint.h>
int digest_match(const uint8_t *buffer,size_t len,const uint8_t *expected_digest,size_t expected_len);
uint8_t cave_cfg_digest_match(const uint8_t (*buffer)[1064],uint64_t len,const uint8_t (*expected)[32]);
#endif
