/* Synthetic public research only. Mature OpenSSL primitives; no Rattle FFI link, no actual configuration, no signature verification or write. */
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
static int digest_match(const uint8_t *buffer, size_t len,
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
static void fixture(uint8_t buf[MAX_SIZE], unsigned n) {
    memset(buf, 0, MAX_SIZE);
    memcpy(buf, "CAVECFG1", 8);
    buf[8] = 1; buf[10] = (uint8_t)n; buf[16] = 7; buf[24] = 8; buf[32] = 90;
    for (unsigned i = 0; i < n; ++i) {
        uint8_t *p = buf + HEADER_SIZE + ROW_SIZE * i;
        p[0] = (uint8_t)(i + 1); p[8] = 10; p[16] = (uint8_t)(20 + i);
        p[24] = 70; p[32] = 8; p[40] = (uint8_t)(30+i); p[48] = 3;
        p[50] = 1; p[51] = 1; p[52] = 7; p[56] = 60;
        if (n == 2 && i == 1) {
            p[8] = 11; p[24] = 80; p[32] = 3; p[48] = 1;
            p[50] = 4; p[51] = 0; p[52] = 0; p[56] = 30;
        }
    }
}
static const uint8_t one[32]={0x5e,0x17,0x2c,0x0a,0x6a,0x50,0xe4,0x2f,0xec,0xef,0xa9,0x48,0x92,0x11,0x91,0xda,0xf8,0x39,0x56,0x44,0x71,0xca,0xa0,0x9f,0x00,0xfe,0xf7,0xee,0xc9,0xdc,0x5c,0x6f};
static const uint8_t two[32]={0x3a,0xb5,0xf6,0x4f,0x35,0xfd,0x63,0x72,0x10,0x87,0xa6,0x7c,0xc1,0xbe,0x75,0x6c,0x23,0xf7,0x9b,0x17,0x7f,0x03,0x76,0x14,0x18,0xf3,0xd9,0xcb,0x89,0xca,0x9e,0x16};
static const uint8_t largest[32]={0xe7,0x12,0x26,0x3d,0x1e,0x89,0x68,0x68,0x46,0x0a,0xc4,0xf9,0x7c,0xf4,0xcd,0x87,0xa1,0x21,0xad,0x4e,0x18,0xee,0x6c,0xf0,0x99,0xf3,0x1b,0x6c,0xb3,0x1f,0x81,0x7c};
#define CHECK(name, expression) do { if (!(expression)) { fprintf(stderr, "FAIL %s\n", name); return 1; } puts("PASS " name); ++passed; } while (0)
int main(void) {
    uint8_t buf[MAX_SIZE], wrong[HASH_SIZE]={0};
    unsigned passed=0;
    printf("OpenSSL runtime %s\n", OpenSSL_version(OPENSSL_VERSION));
    fixture(buf,1);
    CHECK("known_answer_104", digest_match(buf,104,one,32));
    CHECK("wrong_digest", !digest_match(buf,104,wrong,32));
    CHECK("null_buffer", !digest_match(NULL,104,one,32));
    CHECK("null_digest", !digest_match(buf,104,NULL,32));
    CHECK("short_digest", !digest_match(buf,104,one,31));
    CHECK("long_digest", !digest_match(buf,104,one,33));
    CHECK("short_envelope", !digest_match(buf,103,one,32));
    CHECK("extra_byte", !digest_match(buf,105,one,32));
    CHECK("oversize", !digest_match(buf,1065,one,32));
    CHECK("max_size_t", !digest_match(buf,SIZE_MAX,one,32));
    unsigned char calculated[EVP_MAX_MD_SIZE];
    unsigned int size=0;
    buf[10]=0;
    if (EVP_Digest(buf,104,calculated,&size,EVP_sha256(),NULL)!=1 || size!=32) return 1;
    CHECK("zero_count_even_with_matching_digest", !digest_match(buf,104,calculated,32));
    buf[10]=2;
    if (EVP_Digest(buf,104,calculated,&size,EVP_sha256(),NULL)!=1 || size!=32) return 1;
    CHECK("wrong_count_even_with_matching_digest", !digest_match(buf,104,calculated,32));
    buf[10]=1; buf[11]=1;
    CHECK("count_high_byte_invalid", !digest_match(buf,104,one,32));
    fixture(buf,2);
    CHECK("known_answer_168", digest_match(buf,168,two,32));
    int mutations_ok=1;
    for(size_t i=0;i<168;++i) {
        buf[i]^=1;
        if(digest_match(buf,168,two,32)) mutations_ok=0;
        buf[i]^=1;
    }
    CHECK("all_168_single_byte_mutations",mutations_ok);
    fixture(buf,16);
    CHECK("known_answer_1064",digest_match(buf,1064,largest,32));
    mutations_ok=1;
    for(size_t i=0;i<1064;++i) {
        buf[i]^=1;
        if(digest_match(buf,1064,largest,32)) mutations_ok=0;
        buf[i]^=1;
    }
    CHECK("all_1064_single_byte_mutations",mutations_ok);
    printf("%u named tests passed; 1232 mutations rejected\n",passed);
    return 0;
}
