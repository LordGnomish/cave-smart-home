/* Synthetic loopback fixture only; not a production bridge probe. */
#define _POSIX_C_SOURCE 200809L

#include <arpa/inet.h>
#include <errno.h>
#include <fcntl.h>
#include <limits.h>
#include <poll.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#include <openssl/err.h>
#include <openssl/opensslv.h>
#include <openssl/ssl.h>
#include <openssl/x509v3.h>

#define TEST_IDENTITY "bridge.fixture.test"
#define TEST_PORT 18444
#define DEADLINE_MS 2000

static int64_t monotonic_ms(void)
{
    struct timespec ts;

    if (clock_gettime(CLOCK_MONOTONIC, &ts) != 0)
        return -1;

    if (ts.tv_sec < 0 || (uint64_t)ts.tv_sec > (uint64_t)(INT64_MAX - 1000) / 1000u) return -1;
    return (int64_t)ts.tv_sec * 1000 + ts.tv_nsec / 1000000;
}

/* Wait without extending the caller's absolute deadline. */
static int wait_ready(int fd, short events, int64_t deadline)
{
    for (;;) {
        struct pollfd pfd = { fd, events, 0 };
        int64_t now = monotonic_ms();
        int64_t left;
        int timeout;
        int rc;

        if (now < 0)
            return -1;
        if (now >= deadline) {
            errno = ETIMEDOUT;
            return -1;
        }

        left = deadline - now;
        timeout = left > INT_MAX ? INT_MAX : (int)left;

        rc = poll(&pfd, 1, timeout);
        if (rc > 0) {
            if ((pfd.revents & POLLNVAL) != 0) {
                errno = EBADF;
                return -1;
            }
            return 0; /* Includes POLLERR/POLLHUP; the next operation reports it. */
        }
        if (rc == 0) {
            errno = ETIMEDOUT;
            return -1;
        }
        if (errno != EINTR)
            return -1;
    }
}

/* Errors are single, bounded messages; no unbounded OpenSSL error-stack dump. */
static void system_error(const char *operation)
{
    int saved = errno;
    fprintf(stderr, "%s failed: errno=%d\n", operation, saved);
}

static void openssl_error(const char *operation, int ssl_error)
{
    char text[192];
    unsigned long error = ERR_get_error();

    if (error != 0) {
        ERR_error_string_n(error, text, sizeof(text));
        if (ssl_error >= 0)
            fprintf(stderr, "%s: SSL error %d: %s\n",
                    operation, ssl_error, text);
        else
            fprintf(stderr, "%s: %s\n", operation, text);
    } else if (ssl_error >= 0) {
        fprintf(stderr, "%s: SSL error %d\n", operation, ssl_error);
    } else {
        fprintf(stderr, "%s failed\n", operation);
    }

    ERR_clear_error();
}

static int fixture_handshake(const char *fixture_ca)
{
    const struct sockaddr_in destination = {
        .sin_family = AF_INET,
        .sin_port = htons(TEST_PORT),
        .sin_addr = { .s_addr = htonl(INADDR_LOOPBACK) }
    };
    SSL_CTX *ctx = NULL;
    SSL *ssl = NULL;
    X509 *peer = NULL;
    X509_VERIFY_PARAM *param;
    int64_t deadline;
    int fd = -1;
    int status = 1;

    /* A fresh context with only the supplied file as trust; CApath is empty. */
    ctx = SSL_CTX_new(TLS_client_method());
    if (ctx == NULL) {
        openssl_error("SSL_CTX_new", -1);
        goto cleanup;
    }
    if (SSL_CTX_load_verify_locations(ctx, fixture_ca, NULL) != 1) {
        openssl_error("SSL_CTX_load_verify_locations", -1);
        goto cleanup;
    }
    SSL_CTX_set_verify(ctx, SSL_VERIFY_PEER, NULL);
    SSL_CTX_set_session_cache_mode(ctx, SSL_SESS_CACHE_OFF);
    if (SSL_CTX_set_min_proto_version(ctx, TLS1_2_VERSION) != 1) {
        openssl_error("minimum TLS version", -1);
        goto cleanup;
    }

    ssl = SSL_new(ctx);
    if (ssl == NULL) {
        openssl_error("SSL_new", -1);
        goto cleanup;
    }

    param = SSL_get0_param(ssl);
    if (param == NULL) {
        openssl_error("SSL_get0_param", -1);
        goto cleanup;
    }
    X509_VERIFY_PARAM_set_hostflags(param,
        X509_CHECK_FLAG_NEVER_CHECK_SUBJECT | X509_CHECK_FLAG_NO_WILDCARDS);

    /* DNS SAN verification only: no IP verifier and no CN/subject fallback. */
    if (SSL_set1_host(ssl, TEST_IDENTITY) != 1 ||
        SSL_set_tlsext_host_name(ssl, TEST_IDENTITY) != 1) {
        openssl_error("setting identity/SNI", -1);
        goto cleanup;
    }

    /* One deadline covers nonblocking TCP connect plus the TLS handshake. */
    deadline = monotonic_ms();
    if (deadline < 0) {
        system_error("clock_gettime");
        goto cleanup;
    }
    if (deadline > INT64_MAX - DEADLINE_MS) goto cleanup;
    deadline += DEADLINE_MS;

    fd = socket(AF_INET, SOCK_STREAM, 0);
    if (fd < 0) {
        system_error("socket");
        goto cleanup;
    }

    {
        int flags = fcntl(fd, F_GETFL, 0);
        if (flags < 0 || fcntl(fd, F_SETFL, flags | O_NONBLOCK) < 0) {
            system_error("fcntl(O_NONBLOCK)");
            goto cleanup;
        }
    }

    if (SSL_set_fd(ssl, fd) != 1) {
        openssl_error("SSL_set_fd", -1);
        goto cleanup;
    }

    /* Numeric sockaddr only; no resolver or DNS API is involved. */
    if (connect(fd, (const struct sockaddr *)&destination,
                sizeof(destination)) != 0) {
        if (errno != EINPROGRESS && errno != EINTR) {
            system_error("connect");
            goto cleanup;
        }
        if (wait_ready(fd, POLLOUT, deadline) != 0) {
            system_error("connect wait");
            goto cleanup;
        }

        {
            int connect_error = 0;
            socklen_t length = sizeof(connect_error);

            if (getsockopt(fd, SOL_SOCKET, SO_ERROR,
                           &connect_error, &length) != 0) {
                system_error("getsockopt(SO_ERROR)");
                goto cleanup;
            }
            if (connect_error != 0) {
                errno = connect_error;
                system_error("connect");
                goto cleanup;
            }
        }
    }

    for (;;) {
        int rc;
        int ssl_error;

        ERR_clear_error();
        rc = SSL_connect(ssl);
        if (rc == 1)
            break;

        /* No intervening OpenSSL call before SSL_get_error. */
        ssl_error = SSL_get_error(ssl, rc);
        if (ssl_error == SSL_ERROR_WANT_READ ||
            ssl_error == SSL_ERROR_WANT_WRITE) {
            short event = ssl_error == SSL_ERROR_WANT_READ ? POLLIN : POLLOUT;

            if (wait_ready(fd, event, deadline) != 0) {
                system_error("TLS handshake wait");
                goto cleanup;
            }
            continue;
        }

        openssl_error("SSL_connect", ssl_error);
        goto cleanup;
    }

    /* Also reject a locally completed handshake that crossed the deadline. */
    {
        int64_t now = monotonic_ms();
        if (now < 0) {
            system_error("clock_gettime");
            goto cleanup;
        }
        if (now >= deadline) {
            errno = ETIMEDOUT;
            system_error("connect/handshake deadline");
            goto cleanup;
        }
    }

    {
        long verification = SSL_get_verify_result(ssl);
        if (verification != X509_V_OK) {
            fprintf(stderr, "certificate verification failed: result=%ld\n",
                    verification);
            goto cleanup;
        }
    }

#if OPENSSL_VERSION_NUMBER >= 0x30000000L
    peer = SSL_get1_peer_certificate(ssl);
#else
    peer = SSL_get_peer_certificate(ssl);
#endif
    if (peer == NULL) {
        fputs("TLS peer supplied no certificate\n", stderr);
        goto cleanup;
    }

    /* No SSL_read, SSL_write, HTTP, application payload, or SSL_shutdown. */
    puts("synthetic TLS handshake verified");
    status = 0;

cleanup:
    if (peer != NULL)
        X509_free(peer);
    if (ssl != NULL)
        SSL_free(ssl);       /* SSL_set_fd leaves descriptor ownership here. */
    if (ctx != NULL)
        SSL_CTX_free(ctx);
    if (fd >= 0)
        (void)close(fd);     /* Exactly once; never retried after close EINTR. */

    return status;
}

int main(int argc, char **argv)
{
    if (argc != 2 || argv[1][0] == '\0') {
        fputs("usage: fixture_handshake FIXTURE_CA.pem\n", stderr);
        return 2;
    }

    /* Turn a peer reset during a TLS handshake write into an ordinary error. */
    if (signal(SIGPIPE, SIG_IGN) == SIG_ERR) {
        system_error("signal(SIGPIPE)");
        return 2;
    }

    return fixture_handshake(argv[1]);
}
