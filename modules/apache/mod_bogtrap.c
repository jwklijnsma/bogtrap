/*
 * mod_bogtrap: asks the Bogtrap gate whether a visitor may in.
 *
 * Runs once per request, before passwords and access rules. When the gate gives no answer in time
 * the visitor may in: the site does not depend on the gate.
 *
 * Bogtrap On|Off              server, virtual host, directory, location
 * BogtrapLink /path/          the same                      (Link header on HTML pages)
 * BogtrapGate address:port    server, virtual host          (default 127.0.0.1:7001)
 * BogtrapTimeout ms           server, virtual host          (default 250)
 * BogtrapKey string           server, virtual host          (BT_PROXY_KEY of the gate)
 */

#include "httpd.h"
#include "http_config.h"
#include "http_core.h"
#include "http_log.h"
#include "http_protocol.h"
#include "http_request.h"
#include "ap_config.h"
#include "apr_lib.h"
#include "apr_network_io.h"
#include "apr_strings.h"
#include "apr_time.h"

module AP_MODULE_DECLARE_DATA bogtrap_module;
APLOG_USE_MODULE(bogtrap);

typedef struct {
    int enable; /* -1: not set here */
    const char *link;
} dir_conf;

typedef struct {
    apr_sockaddr_t *gate;
    apr_interval_time_t timeout; /* -1: not set here */
    const char *key;
} server_conf;

/* ---- the question ---- */

/* Apache joins folded headers and may leave control characters: they must not end a line here. */
static void add(request_rec *r, char **text, const char *name, const char *value, apr_size_t max)
{
    char *copy, *p;

    if (!value || !*value) {
        return;
    }
    copy = apr_pstrndup(r->pool, value, max);
    for (p = copy; *p; p++) {
        if (apr_iscntrl(*p)) {
            *p = ' ';
        }
    }
    *text = apr_pstrcat(r->pool, *text, name, ": ", copy, "\r\n", NULL);
}

/* The status of the answer, 0 when there is none. */
static int ask(request_rec *r, server_conf *conf)
{
    apr_socket_t *s = NULL;
    apr_time_t end = apr_time_now() + conf->timeout;
    apr_size_t len, sent = 0, got = 0;
    apr_status_t rv;
    char answer[256];
    int status = 0;
    char *text = "GET /check HTTP/1.1\r\nHost: gate\r\nConnection: close\r\n";
    const char *site = apr_table_get(r->headers_in, "Sec-Fetch-Site");

    add(r, &text, "X-Forwarded-For", r->useragent_ip, 64);
    add(r, &text, "X-Forwarded-Method", r->method, 32);
    add(r, &text, "X-Forwarded-Uri", r->unparsed_uri, 1024);
    add(r, &text, "X-Forwarded-Host", r->hostname, 256);
    add(r, &text, "X-Bogtrap-Key", conf->key, 256);
    add(r, &text, "User-Agent", apr_table_get(r->headers_in, "User-Agent"), 512);
    add(r, &text, "Authorization", apr_table_get(r->headers_in, "Authorization"), 4096);
    add(r, &text, "X-Api-Key", apr_table_get(r->headers_in, "X-Api-Key"), 1024);
    if (site && !strcmp(site, "cross-site")) {
        add(r, &text, "Sec-Fetch-Site", site, 16);
    }
    text = apr_pstrcat(r->pool, text, "\r\n", NULL);

    rv = apr_socket_create(&s, conf->gate->family, SOCK_STREAM, APR_PROTO_TCP, r->pool);
    if (rv == APR_SUCCESS) {
        apr_socket_opt_set(s, APR_TCP_NODELAY, 1);
        apr_socket_timeout_set(s, conf->timeout);
        rv = apr_socket_connect(s, conf->gate);
    }
    len = strlen(text);
    while (rv == APR_SUCCESS && sent < len) {
        apr_size_t n = len - sent;
        rv = apr_socket_send(s, text + sent, &n);
        sent += n;
    }
    /* "HTTP/1.1 200" is all that matters */
    while (rv == APR_SUCCESS && got < 12) {
        apr_size_t n = sizeof(answer) - 1 - got;
        apr_interval_time_t left = end - apr_time_now();
        if (left <= 0) {
            rv = APR_TIMEUP;
            break;
        }
        apr_socket_timeout_set(s, left);
        rv = apr_socket_recv(s, answer + got, &n);
        got += n;
    }
    if (got >= 12 && !strncmp(answer, "HTTP/1.", 7)) {
        answer[got] = '\0';
        status = atoi(answer + 9);
    }
    if (s) {
        apr_socket_close(s);
    }
    if (status != 200 && status != 403) {
        ap_log_rerror(APLOG_MARK, APLOG_WARNING, rv, r, "bogtrap: no usable answer from the gate (%d), let in", status);
    }
    return status;
}

static int check(request_rec *r)
{
    dir_conf *dir = ap_get_module_config(r->per_dir_config, &bogtrap_module);
    server_conf *conf = ap_get_module_config(r->server->module_config, &bogtrap_module);

    if (dir->enable != 1 || !conf->gate || !ap_is_initial_req(r)) {
        return DECLINED;
    }
    return ask(r, conf) == 403 ? HTTP_FORBIDDEN : DECLINED;
}

/* ---- the hint ---- */

static apr_status_t link_filter(ap_filter_t *f, apr_bucket_brigade *bb)
{
    request_rec *r = f->r;
    dir_conf *dir = ap_get_module_config(r->per_dir_config, &bogtrap_module);

    if (r->status == HTTP_OK && r->content_type && !strncasecmp(r->content_type, "text/html", 9)) {
        apr_table_addn(r->headers_out, "Link", dir->link);
    }
    ap_remove_output_filter(f);
    return ap_pass_brigade(f->next, bb);
}

static void insert_link(request_rec *r)
{
    dir_conf *dir = ap_get_module_config(r->per_dir_config, &bogtrap_module);

    if (dir->enable == 1 && dir->link && !r->main) {
        ap_add_output_filter("BOGTRAP_LINK", NULL, r, r->connection);
    }
}

/* ---- configuration ---- */

static void *create_dir(apr_pool_t *p, char *path)
{
    dir_conf *c = apr_pcalloc(p, sizeof(*c));
    c->enable = -1;
    return c;
}

static void *merge_dir(apr_pool_t *p, void *base, void *more)
{
    dir_conf *a = base, *b = more, *c = apr_pcalloc(p, sizeof(*c));
    c->enable = b->enable == -1 ? a->enable : b->enable;
    c->link = b->link ? b->link : a->link;
    return c;
}

static void *create_server(apr_pool_t *p, server_rec *s)
{
    server_conf *c = apr_pcalloc(p, sizeof(*c));
    c->timeout = -1;
    return c;
}

static void *merge_server(apr_pool_t *p, void *base, void *more)
{
    server_conf *a = base, *b = more, *c = apr_pcalloc(p, sizeof(*c));
    c->gate = b->gate ? b->gate : a->gate;
    c->timeout = b->timeout == -1 ? a->timeout : b->timeout;
    c->key = b->key ? b->key : a->key;
    return c;
}

static const char *set_gate_address(apr_pool_t *p, server_conf *c, const char *text)
{
    char *host, *scope;
    apr_port_t port;

    if (apr_parse_addr_port(&host, &scope, &port, text, p) != APR_SUCCESS || !host || !port) {
        return "BogtrapGate needs an address and a port, such as 127.0.0.1:7001";
    }
    if (apr_sockaddr_info_get(&c->gate, host, APR_UNSPEC, port, 0, p) != APR_SUCCESS) {
        return apr_psprintf(p, "BogtrapGate: cannot find %s", host);
    }
    return NULL;
}

static server_conf *server_of(cmd_parms *cmd)
{
    return ap_get_module_config(cmd->server->module_config, &bogtrap_module);
}

static const char *set_gate(cmd_parms *cmd, void *dir, const char *text)
{
    const char *wrong = ap_check_cmd_context(cmd, NOT_IN_DIR_LOC_FILE);
    return wrong ? wrong : set_gate_address(cmd->pool, server_of(cmd), text);
}

static const char *set_timeout(cmd_parms *cmd, void *dir, const char *text)
{
    const char *wrong = ap_check_cmd_context(cmd, NOT_IN_DIR_LOC_FILE);
    int ms = atoi(text);

    if (wrong) {
        return wrong;
    }
    if (ms < 1 || ms > 10000) {
        return "BogtrapTimeout is 1 to 10000 milliseconds";
    }
    server_of(cmd)->timeout = apr_time_from_msec(ms);
    return NULL;
}

static const char *set_key(cmd_parms *cmd, void *dir, const char *text)
{
    const char *wrong = ap_check_cmd_context(cmd, NOT_IN_DIR_LOC_FILE);
    if (!wrong) {
        server_of(cmd)->key = text;
    }
    return wrong;
}

static const char *set_link(cmd_parms *cmd, void *dir, const char *text)
{
    const char *p;

    for (p = text; *p; p++) {
        if (*p <= ' ' || *p >= 0x7f || strchr("<>\"", *p)) {
            return "BogtrapLink has a character that is not allowed";
        }
    }
    if (*text != '/') {
        return "BogtrapLink must start with a slash";
    }
    ((dir_conf *) dir)->link = apr_pstrcat(cmd->pool, "<", text, ">; rel=\"archives\"", NULL);
    return NULL;
}

static const char *set_enable(cmd_parms *cmd, void *dir, int on)
{
    ((dir_conf *) dir)->enable = on;
    return NULL;
}

/* Not in .htaccess: a site that was broken into must not be able to turn it off. */
static const command_rec commands[] = {
    AP_INIT_FLAG("Bogtrap", set_enable, NULL, RSRC_CONF | ACCESS_CONF, "Ask the gate about every visitor"),
    AP_INIT_TAKE1("BogtrapLink", set_link, NULL, RSRC_CONF | ACCESS_CONF, "Path of the first decoy, for a Link header"),
    AP_INIT_TAKE1("BogtrapGate", set_gate, NULL, RSRC_CONF, "Address and port of the check"),
    AP_INIT_TAKE1("BogtrapTimeout", set_timeout, NULL, RSRC_CONF, "Longest wait for the gate, in milliseconds"),
    AP_INIT_TAKE1("BogtrapKey", set_key, NULL, RSRC_CONF, "BT_PROXY_KEY of the gate"),
    { NULL }
};

/* Fills in what was not set, after all files were read and merged. */
static int defaults(apr_pool_t *p, apr_pool_t *plog, apr_pool_t *ptemp, server_rec *s)
{
    for (; s; s = s->next) {
        server_conf *c = ap_get_module_config(s->module_config, &bogtrap_module);
        if (c->timeout == -1) {
            c->timeout = apr_time_from_msec(250);
        }
        if (!c->gate) {
            set_gate_address(p, c, "127.0.0.1:7001");
        }
    }
    return OK;
}

static void hooks(apr_pool_t *p)
{
    ap_hook_post_config(defaults, NULL, NULL, APR_HOOK_MIDDLE);
    ap_hook_access_checker(check, NULL, NULL, APR_HOOK_REALLY_FIRST);
    ap_hook_insert_filter(insert_link, NULL, NULL, APR_HOOK_LAST);
    ap_register_output_filter("BOGTRAP_LINK", link_filter, NULL, AP_FTYPE_CONTENT_SET);
}

module AP_MODULE_DECLARE_DATA bogtrap_module = {
    STANDARD20_MODULE_STUFF, create_dir, merge_dir, create_server, merge_server, commands, hooks
};
