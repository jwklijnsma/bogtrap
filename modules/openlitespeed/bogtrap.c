/*
 * bogtrap for OpenLiteSpeed: asks the Bogtrap gate whether a visitor may in, and passes the decoys
 * on to the gate. Works for every website from the server configuration, no website is changed.
 *
 * module bogtrap {
 *   ls_enabled      1
 *   check           127.0.0.1:7001      address of the check
 *   decoys          127.0.0.1:7000      address of the decoys
 *   proxykey        /etc/bogtrap/proxy.key   file with BT_PROXY_KEY of the gate, for root alone
 *   prefix          ops-archive         path of the decoys
 *   timeout         50                  longest wait for the check, in milliseconds
 * }
 *
 * The key has a file of its own because OpenLiteSpeed gives its configuration away to other users.
 * It is read while the server is still root.
 *
 * The check waits for the answer, and a worker of OpenLiteSpeed serves all its visitors from one
 * thread. So the wait is short, and after FAILURES failures in a row nobody is checked for PAUSE
 * seconds: the websites do not depend on the gate. The decoys never wait: they use the events of
 * the server.
 *
 * Copyright (C) 2027 Jan Wiebe Klijnsma. GPL-3.0-or-later, as the interface of OpenLiteSpeed; the
 * rest of Bogtrap is MIT.
 */
#define _GNU_SOURCE
#include <ls.h>

#include <arpa/inet.h>
#include <ctype.h>
#include <errno.h>
#include <fcntl.h>
#include <netinet/in.h>
#include <netinet/tcp.h>
#include <poll.h>
#include <stdlib.h>
#include <string.h>
#include <strings.h>
#include <sys/socket.h>
#include <time.h>
#include <unistd.h>

#define MNAME bogtrap
#define FAILURES 3
#define PAUSE 5
#define MAX_BODY (64 * 1024)
#define MAX_HEAD (16 * 1024)
#define MAX_HEADERS 64
#define HEAD_WAIT 30 /* seconds for the first line of a decoy */

__attribute__((visibility("default"))) extern lsi_module_t MNAME;

typedef struct {
    struct sockaddr_in check, decoys;
    char key[257];
    char prefix[41];
    char link[80];
    int link_len;
    int timeout;
} conf_t;

/* ---- text with a fixed size ---- */

typedef struct {
    char *at;
    size_t len, max;
    int full;
} text_t;

static void put(text_t *t, const char *s, size_t n)
{
    if (t->full || n > t->max - t->len) {
        t->full = 1;
        return;
    }
    memcpy(t->at + t->len, s, n);
    t->len += n;
}

static void puts_(text_t *t, const char *s)
{
    put(t, s, strlen(s));
}

/* Control characters must not end a line here. */
static void header(text_t *t, const char *name, const char *value, int n, int max)
{
    size_t from;

    if (!value || n <= 0) {
        return;
    }
    puts_(t, name);
    puts_(t, ": ");
    from = t->len;
    put(t, value, n < max ? n : max);
    for (; !t->full && from < t->len; from++) {
        if (iscntrl((unsigned char) t->at[from])) {
            t->at[from] = ' ';
        }
    }
    puts_(t, "\r\n");
}

/* ---- the check ---- */

static long long now_ms(void)
{
    struct timespec t;
    clock_gettime(CLOCK_MONOTONIC, &t);
    return t.tv_sec * 1000LL + t.tv_nsec / 1000000;
}

static int wait_until(int fd, short what, long long end)
{
    struct pollfd p = { fd, what, 0 };
    int n;

    for (;;) {
        long long left = end - now_ms();
        if (left <= 0) {
            return 0;
        }
        n = poll(&p, 1, (int) left);
        if (n >= 0 || errno != EINTR) {
            return n > 0;
        }
    }
}

static int open_socket(const struct sockaddr_in *to)
{
    int one = 1, fd = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);

    if (fd < 0) {
        return -1;
    }
    setsockopt(fd, IPPROTO_TCP, TCP_NODELAY, &one, sizeof(one));
    if (connect(fd, (const struct sockaddr *) to, sizeof(*to)) < 0 && errno != EINPROGRESS) {
        close(fd);
        return -1;
    }
    return fd;
}

/* The status of the answer, 0 when there is none. */
static int ask(const conf_t *c, const char *text, size_t len)
{
    long long end = now_ms() + c->timeout;
    char answer[16];
    size_t sent = 0, got = 0;
    int status = 0, fd = open_socket(&c->check);

    if (fd < 0) {
        return 0;
    }
    while (sent < len && wait_until(fd, POLLOUT, end)) {
        ssize_t n = send(fd, text + sent, len - sent, MSG_NOSIGNAL);
        if (n > 0) {
            sent += n;
        } else if (n == 0 || (errno != EAGAIN && errno != EINTR)) {
            break;
        }
    }
    /* "HTTP/1.1 200" is all that matters */
    while (sent == len && got < 12 && wait_until(fd, POLLIN, end)) {
        ssize_t n = recv(fd, answer + got, 12 - got, 0);
        if (n > 0) {
            got += n;
        } else if (n == 0 || (errno != EAGAIN && errno != EINTR)) {
            break;
        }
    }
    close(fd);
    if (got == 12 && !memcmp(answer, "HTTP/1.", 7)) {
        answer[12] = '\0';
        status = atoi(answer + 9);
    }
    return status;
}

/* The path and query as the visitor sent them, before any rewriting; 0 when there is none. */
static int sent_uri(const lsi_session_t *s, char *buf, int size)
{
    int n = g_api->get_req_org_uri(s, buf, size - 1);
    char *p, *slash;

    if (n <= 0 || n >= size) {
        return 0;
    }
    buf[n] = '\0';
    /* "GET http://host/path" is allowed too */
    if (buf[0] != '/') {
        p = strstr(buf, "://");
        slash = p ? strchr(p + 3, '/') : NULL;
        if (!slash) {
            return 0;
        }
        n -= slash - buf;
        memmove(buf, slash, n + 1);
    }
    return n;
}

static int method(const lsi_session_t *s, char *buf, int size)
{
    int n = g_api->get_req_var_by_id(s, LSI_VAR_REQ_METHOD, buf, size - 1);

    if (n <= 0 || n >= size) {
        return 0;
    }
    buf[n] = '\0';
    return n;
}

/* /prefix, /prefix/..., /.env... The same paths as with the other web servers. */
static int is_decoy(const conf_t *c, const char *uri, int len)
{
    int n = (int) strlen(c->prefix);

    if (len >= 5 && !memcmp(uri, "/.env", 5)) {
        return 1;
    }
    return len > n && uri[0] == '/' && !memcmp(uri + 1, c->prefix, n)
        && (len == n + 1 || uri[n + 1] == '/' || uri[n + 1] == '?');
}

/* ---- a decoy: a request to the gate that runs on the events of the server ---- */

typedef struct {
    const lsi_session_t *session;
    const conf_t *conf;
    ls_edio_t *io;
    int fd;
    int decoy;      /* this request is for the gate */
    int headed;     /* the headers of the gate were passed on */
    time_t started;
    char *out;
    size_t out_len, out_at;
    char in[MAX_HEAD];
    size_t in_len;
} job_t;

static void hang_up(job_t *j)
{
    if (j->io) {
        g_api->edio_remove(j->io);
        j->io = NULL;
    }
    if (j->fd >= 0) {
        close(j->fd);
        j->fd = -1;
    }
    free(j->out);
    j->out = NULL;
}

static int release(void *data)
{
    job_t *j = data;

    if (j) {
        hang_up(j);
        free(j);
    }
    return 0;
}

static job_t *job_of(const lsi_session_t *s)
{
    return g_api->get_module_data(s, &MNAME, LSI_DATA_HTTP);
}

static void finish(job_t *j)
{
    const lsi_session_t *s = j->session;

    hang_up(j);
    if (!j->headed) {
        j->headed = 1;
        g_api->set_status_code(s, 404);
    }
    g_api->end_resp(s); /* j may be gone after this */
}

static int hop(const char *name, size_t n)
{
    static const char *const names[] = {
        "connection", "keep-alive", "proxy-connection", "transfer-encoding", "te", "trailer",
        "upgrade", "expect", "content-length", "accept-encoding", "x-forwarded-for", "x-real-ip",
        "forwarded", "x-bogtrap-key", "host", "date", "server", NULL
    };
    int i;

    for (i = 0; names[i]; i++) {
        if (strlen(names[i]) == n && !strncasecmp(names[i], name, n)) {
            return 1;
        }
    }
    return 0;
}

/* Passes the headers on. 0: not complete yet, -1: not an answer. */
static int pass_head(job_t *j)
{
    char *end, *line, *next;
    size_t rest;
    int status;

    j->in[j->in_len] = '\0';
    end = memmem(j->in, j->in_len, "\r\n\r\n", 4);
    if (!end) {
        return j->in_len >= sizeof(j->in) - 1 ? -1 : 0;
    }
    if (strncmp(j->in, "HTTP/1.", 7) || (status = atoi(j->in + 9)) < 200 || status > 599) {
        return -1;
    }
    end[2] = '\0';
    g_api->set_status_code(j->session, status);
    for (line = strstr(j->in, "\r\n") + 2; *line; line = next) {
        char *colon, *value;

        next = strstr(line, "\r\n");
        *next = '\0';
        next += 2;
        colon = strchr(line, ':');
        if (!colon || hop(line, colon - line)) {
            continue;
        }
        for (value = colon + 1; *value == ' '; value++) {
        }
        if (colon - line == 12 && !strncasecmp(line, "content-type", 12)) {
            g_api->set_resp_header(j->session, LSI_RSPHDR_CONTENT_TYPE, NULL, 0, value, (int) strlen(value), LSI_HEADEROP_SET);
        } else {
            g_api->set_resp_header(j->session, LSI_RSPHDR_UNKNOWN, line, (int) (colon - line), value, (int) strlen(value), LSI_HEADEROP_ADD);
        }
    }
    j->headed = 1;
    rest = j->in_len - (end + 4 - j->in);
    if (rest) {
        g_api->append_resp_body(j->session, end + 4, (int) rest);
    }
    g_api->flush(j->session);
    return 1;
}

static int on_event(int fd, ls_edio_t *io, short event)
{
    job_t *j = io->pParam;
    int added = 0, rounds;

    if (j->out) {
        ssize_t n = send(fd, j->out + j->out_at, j->out_len - j->out_at, MSG_NOSIGNAL);
        if (n < 0 && errno != EAGAIN && errno != EINTR) {
            finish(j);
            return 0;
        }
        if (n > 0) {
            j->out_at += n;
        }
        if (j->out_at < j->out_len) {
            return 0;
        }
        free(j->out);
        j->out = NULL;
        g_api->edio_modify(io, POLLOUT, 0);
        return 0;
    }
    for (rounds = 0; rounds < 8; rounds++) {
        char buf[8192];
        int head = !j->headed;
        ssize_t n = head ? recv(fd, j->in + j->in_len, sizeof(j->in) - 1 - j->in_len, 0) : recv(fd, buf, sizeof(buf), 0);

        if (n < 0 && errno == EINTR) {
            continue;
        }
        if (n < 0 && errno == EAGAIN) {
            break;
        }
        if (n <= 0) {
            finish(j);
            return 0;
        }
        if (head) {
            j->in_len += n;
            if (pass_head(j) < 0) {
                finish(j);
                return 0;
            }
        } else if (g_api->append_resp_body(j->session, buf, (int) n) < 0) {
            finish(j);
            return 0;
        } else {
            added = 1;
        }
    }
    if (added) {
        g_api->flush(j->session);
    }
    return 0;
}

/* Every second. */
static int on_second(int fd, ls_edio_t *io)
{
    job_t *j = io->pParam;

    if (!j->headed && time(NULL) - j->started > HEAD_WAIT) {
        finish(j);
    }
    return 0;
}

static int begin(const lsi_session_t *s)
{
    job_t *j = job_of(s);
    struct iovec names[MAX_HEADERS], values[MAX_HEADERS];
    char uri[8192], verb[33], number[32];
    const char *ip;
    int i, n, len = 0, uri_len;
    int64_t body = 0;
    text_t t = { 0 };

    if (!j || j->fd >= 0) {
        return 404;
    }
    uri_len = sent_uri(s, uri, sizeof(uri));
    if (!uri_len || !method(s, verb, sizeof(verb))) {
        return 404;
    }
    if (g_api->is_req_body_finished(s)) {
        void *buf = g_api->get_req_body_buf(s);
        body = buf ? g_api->get_body_buf_size(buf) : 0;
        if (body < 0 || body > MAX_BODY) {
            return 413;
        }
    }
    t.max = 2 * 65536 + (size_t) body;
    t.at = malloc(t.max);
    if (!t.at) {
        return 404;
    }
    puts_(&t, verb);
    puts_(&t, " ");
    put(&t, uri, uri_len);
    puts_(&t, " HTTP/1.0\r\nConnection: close\r\n"); /* 1.0: an answer without chunks */
    ip = g_api->get_client_ip(s, &len);
    header(&t, "X-Forwarded-For", ip, len, 64);
    header(&t, "X-Bogtrap-Key", j->conf->key, (int) strlen(j->conf->key), 256);
    ip = g_api->get_req_header_by_id(s, LSI_HDR_HOST, &len);
    header(&t, "Host", ip, len, 256);
    n = g_api->get_req_headers(s, names, values, MAX_HEADERS);
    for (i = 0; i < n; i++) {
        char name[65];
        size_t k;
        if (names[i].iov_len == 0 || names[i].iov_len > 64 || hop(names[i].iov_base, names[i].iov_len)) {
            continue;
        }
        memcpy(name, names[i].iov_base, names[i].iov_len);
        name[names[i].iov_len] = '\0';
        for (k = 0; name[k] && (isalnum((unsigned char) name[k]) || name[k] == '-' || name[k] == '_'); k++) {
        }
        if (!name[k]) {
            header(&t, name, values[i].iov_base, (int) values[i].iov_len, 8192);
        }
    }
    if (body) {
        snprintf(number, sizeof(number), "%lld", (long long) body);
        header(&t, "Content-Length", number, (int) strlen(number), 32);
    }
    puts_(&t, "\r\n");
    while (body > 0 && !t.full) {
        char chunk[4096];
        int got = g_api->read_req_body(s, chunk, sizeof(chunk));
        if (got <= 0) {
            break;
        }
        put(&t, chunk, got);
        body -= got;
    }
    if (t.full || body > 0) {
        free(t.at);
        return 400;
    }

    j->fd = open_socket(&j->conf->decoys);
    if (j->fd < 0) {
        free(t.at);
        return 404;
    }
    j->out = t.at;
    j->out_len = t.len;
    j->started = time(NULL);
    j->io = g_api->edio_reg(j->fd, on_event, on_second, POLLIN | POLLOUT | POLLHUP | POLLERR, j);
    if (!j->io) {
        hang_up(j);
        return 404;
    }
    g_api->set_handler_write_state(s, 0);
    return 0;
}

static int on_write(const lsi_session_t *s)
{
    /* Nothing more to send until the gate says more. */
    g_api->set_handler_write_state(s, 0);
    return LSI_RSP_MORE;
}

static int clean_up(const lsi_session_t *s)
{
    job_t *j = job_of(s);

    if (j) {
        hang_up(j);
    }
    return 0;
}

static lsi_reqhdlr_t handler = { begin, NULL, on_write, clean_up, NULL, NULL, NULL };

/* ---- hooks ---- */

static int on_header(lsi_param_t *p)
{
    static int failures;
    static long long paused_until;
    const lsi_session_t *s = p->session;
    const conf_t *c = g_api->get_config(s, &MNAME);
    char uri[8192], verb[33], text[16384];
    const char *v;
    int uri_len, len = 0, status;
    text_t t = { text, 0, sizeof(text), 0 };

    if (!c || !c->key[0]) {
        return LSI_OK;
    }
    uri_len = sent_uri(s, uri, sizeof(uri));
    if (!uri_len) {
        /* Too long or strange. Not a way around the check. */
        uri_len = (int) strlen(strcpy(uri, "/"));
    }
    if (!method(s, verb, sizeof(verb))) {
        strcpy(verb, "GET");
    }
    if (is_decoy(c, uri, uri_len)) {
        job_t *j = job_of(s);
        if (!j) {
            j = calloc(1, sizeof(*j));
            if (!j) {
                return LSI_OK;
            }
            j->fd = -1;
            j->session = s;
            j->conf = c;
            if (g_api->set_module_data(s, &MNAME, LSI_DATA_HTTP, j) != LS_OK) {
                free(j);
                return LSI_OK;
            }
        }
        j->decoy = 1;
        if (g_api->get_req_content_length(s) != 0) {
            g_api->set_req_wait_full_body(s);
        }
        return LSI_OK;
    }

    if (paused_until > now_ms()) {
        return LSI_OK;
    }
    puts_(&t, "GET /check HTTP/1.1\r\nHost: gate\r\nConnection: close\r\n");
    v = g_api->get_client_ip(s, &len);
    header(&t, "X-Forwarded-For", v, len, 64);
    header(&t, "X-Forwarded-Method", verb, (int) strlen(verb), 32);
    header(&t, "X-Forwarded-Uri", uri, uri_len, 1024);
    v = g_api->get_req_header_by_id(s, LSI_HDR_HOST, &len);
    header(&t, "X-Forwarded-Host", v, len, 256);
    header(&t, "X-Bogtrap-Key", c->key, (int) strlen(c->key), 256);
    v = g_api->get_req_header_by_id(s, LSI_HDR_USERAGENT, &len);
    header(&t, "User-Agent", v, len, 512);
    v = g_api->get_req_header_by_id(s, LSI_HDR_AUTHORIZATION, &len);
    header(&t, "Authorization", v, len, 4096);
    len = 0;
    v = g_api->get_req_header(s, "X-Api-Key", 9, &len);
    header(&t, "X-Api-Key", v, len, 1024);
    len = 0;
    v = g_api->get_req_header(s, "Sec-Fetch-Site", 14, &len);
    if (v && len == 10 && !memcmp(v, "cross-site", 10)) {
        header(&t, "Sec-Fetch-Site", v, len, 16);
    }
    puts_(&t, "\r\n");
    if (t.full) {
        return LSI_OK;
    }
    status = ask(c, text, t.len);
    if (status == 200 || status == 403) {
        failures = 0;
    } else if (++failures >= FAILURES) {
        failures = 0;
        paused_until = now_ms() + PAUSE * 1000;
        g_api->log(s, LSI_LOG_WARN, "[bogtrap] no usable answer from the gate (%d), nobody is checked for %d seconds\n", status, PAUSE);
    }
    if (status == 403) {
        g_api->set_status_code(s, 403);
        return LSI_DENY;
    }
    return LSI_OK;
}

static int on_map(lsi_param_t *p)
{
    job_t *j = job_of(p->session);

    if (j && j->decoy && j->fd < 0 && !j->headed) {
        g_api->register_req_handler(p->session, &MNAME, 0);
    }
    return LSI_OK;
}

static int on_answer(lsi_param_t *p)
{
    const lsi_session_t *s = p->session;
    const conf_t *c = g_api->get_config(s, &MNAME);
    job_t *j = job_of(s);
    struct iovec type[1];

    if (c && c->link_len && !(j && j->decoy) && g_api->get_status_code(s) == 200
        && g_api->get_resp_header(s, LSI_RSPHDR_CONTENT_TYPE, NULL, 0, type, 1) == 1
        && type[0].iov_len >= 9 && !strncasecmp(type[0].iov_base, "text/html", 9)) {
        g_api->set_resp_header(s, LSI_RSPHDR_UNKNOWN, "Link", 4, c->link, c->link_len, LSI_HEADEROP_ADD);
    }
    return LSI_OK;
}

static int on_end(lsi_param_t *p)
{
    g_api->free_module_data(p->session, &MNAME, LSI_DATA_HTTP, release);
    return LSI_OK;
}

static lsi_serverhook_t hooks[] = {
    { LSI_HKPT_RCVD_REQ_HEADER, on_header, LSI_HOOK_FIRST, LSI_FLAG_ENABLED },
    { LSI_HKPT_URI_MAP, on_map, LSI_HOOK_FIRST, LSI_FLAG_ENABLED },
    { LSI_HKPT_RCVD_RESP_HEADER, on_answer, LSI_HOOK_LAST, LSI_FLAG_ENABLED },
    { LSI_HKPT_HTTP_END, on_end, LSI_HOOK_LAST, LSI_FLAG_ENABLED },
    LSI_HOOK_END
};

/* ---- configuration ---- */

enum { CHECK, DECOYS, KEY, PREFIX, TIMEOUT };
static lsi_config_key_t keys[] = {
    { "check", CHECK, 0 }, { "decoys", DECOYS, 0 }, { "proxykey", KEY, 0 },
    { "prefix", PREFIX, 0 }, { "timeout", TIMEOUT, 0 }, { NULL, 0, 0 }
};

static int address(struct sockaddr_in *to, const char *text)
{
    char host[64];
    const char *colon = strchr(text, ':');
    int port = colon ? atoi(colon + 1) : 0;

    if (!colon || (size_t) (colon - text) >= sizeof(host) || port < 1 || port > 65535) {
        return -1;
    }
    memcpy(host, text, colon - text);
    host[colon - text] = '\0';
    memset(to, 0, sizeof(*to));
    to->sin_family = AF_INET;
    to->sin_port = htons(port);
    return inet_pton(AF_INET, host, &to->sin_addr) == 1 ? 0 : -1;
}

static int read_key(conf_t *c, const char *path)
{
    char text[258];
    int fd = open(path, O_RDONLY | O_CLOEXEC);
    ssize_t n = fd < 0 ? -1 : read(fd, text, sizeof(text) - 1);

    if (fd >= 0) {
        close(fd);
    }
    while (n > 0 && isspace((unsigned char) text[n - 1])) {
        n--;
    }
    if (n <= 0 || n >= (ssize_t) sizeof(c->key)) {
        return -1;
    }
    memcpy(c->key, text, n);
    c->key[n] = '\0';
    return 0;
}

static void *parse(module_param_info_t *params, int count, void *initial, int level, const char *name)
{
    conf_t *c = calloc(1, sizeof(*c));
    int i;

    if (!c) {
        return NULL;
    }
    if (initial) {
        *c = *(conf_t *) initial;
    } else {
        address(&c->check, "127.0.0.1:7001");
        address(&c->decoys, "127.0.0.1:7000");
        strcpy(c->prefix, "ops-archive");
        c->timeout = 50;
    }
    /* Only from the server configuration: no website can change this. */
    for (i = 0; params && level == LSI_CFG_SERVER && i < count; i++) {
        char value[257];
        int n = params[i].val_len, bad = n <= 0 || n > 256;

        if (!bad) {
            memcpy(value, params[i].val, n);
            value[n] = '\0';
            switch (params[i].key_index) {
            case CHECK: bad = address(&c->check, value); break;
            case DECOYS: bad = address(&c->decoys, value); break;
            case KEY: bad = read_key(c, value); break;
            case PREFIX:
                bad = n > 40 || n < 3 || (int) strspn(value, "abcdefghijklmnopqrstuvwxyz0123456789-") != n;
                if (!bad) {
                    strcpy(c->prefix, value);
                }
                break;
            case TIMEOUT:
                bad = atoi(value) < 1 || atoi(value) > 1000;
                if (!bad) {
                    c->timeout = atoi(value);
                }
                break;
            }
        }
        if (bad) {
            g_api->log(NULL, LSI_LOG_ERROR, "[bogtrap] strange value for %s, not used\n", keys[params[i].key_index].config_key);
        }
    }
    c->link_len = snprintf(c->link, sizeof(c->link), "</%s/>; rel=\"archives\"", c->prefix);
    return c;
}

static void forget(void *c)
{
    free(c);
}

static lsi_confparser_t parser = { parse, forget, keys };

static int init(lsi_module_t *m)
{
    return g_api->init_module_data(m, release, LSI_DATA_HTTP);
}

__attribute__((visibility("default"))) lsi_module_t MNAME = { LSI_MODULE_SIGNATURE, init, &handler, &parser, "bogtrap", hooks, { 0 } };
