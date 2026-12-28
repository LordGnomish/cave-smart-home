/* Synthetic public research only. Mature OpenSSL primitives; no Rattle FFI link, no actual configuration, no signature verification or write. */
#include "digest_boundary.h"
#include <openssl/crypto.h>
#include <openssl/evp.h>
#include <openssl/opensslv.h>
#include <stdint.h>
#include <stddef.h>
#include <stdio.h>
#include <string.h>

enum { HEADER_SIZE = 40, ROW_SIZE = 64, MAX_SIZE = 1064, HASH_SIZE = 32 };
/* buffer must be owned and immutable for this call and subsequent decoding;
 * lengths are the actual accessible sizes, not attacker-declared lengths.
 * expected_digest is independently authenticated by a future trust adapter.
 * No global state, allocation based on declared count, or external I/O. */
int digest_match(const uint8_t *buffer, size_t len,
                        const uint8_t *expected_digest, size_t expected_len) {
    if (!buffer || !expected_digest || expected_len != HASH_SIZE ||
        len < HEADER_SIZE + ROW_SIZE || len > MAX_SIZE ||
        (len - HEADER_SIZE) % ROW_SIZE != 0) return 0;
    if (memcmp(buffer, "CAVECFG1", 8) != 0) return 0;
    const unsigned count = (unsigned)buffer[10] | ((unsigned)buffer[11] << 8);
    if (count < 1 || count > 16 ||
        len != HEADER_SIZE + ROW_SIZE * (size_t)count) return 0;
    unsigned char actual[EVP_MAX_MD_SIZE] = {0};
    unsigned int actual_len = 0;
    if (EVP_Digest(buffer, len, actual, &actual_len, EVP_sha256(), NULL) != 1 ||
        actual_len != HASH_SIZE) return 0;
    return CRYPTO_memcmp(actual, expected_digest, HASH_SIZE) == 0;
}

/* Rattle sends fixed-size borrowed arrays and an independent exact valid prefix length.
 * This function is the sole conditional foreign import. No pointer retention or writes. */
uint8_t cave_cfg_digest_match(const uint8_t (*buffer)[1064], uint64_t len, const uint8_t (*expected)[32]) {
    if (!buffer || !expected || len>1064) return 0;
    return (uint8_t)digest_match(*buffer,(size_t)len,*expected,32);
}
