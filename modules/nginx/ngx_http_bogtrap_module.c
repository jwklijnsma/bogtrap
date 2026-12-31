/*
 * ngx_http_bogtrap_module: asks the Bogtrap gate whether a visitor may in.
 *
 * Runs once per request, before access rules and limits. Never blocks the worker. When the gate
 * gives no answer in time the visitor may in: the site does not depend on the gate.
 *
 * bogtrap on|off;                 http, server, location
 * bogtrap_gate address:port;      http, server, location   (default 127.0.0.1:7001)
 * bogtrap_timeout time;           http, server, location   (default 250ms)
 * bogtrap_key string;             http, server, location   (BT_PROXY_KEY of the gate)
 * bogtrap_link /path/;            http, server, location   (Link header on HTML pages)
 */

#include <ngx_config.h>
#include <ngx_core.h>
#include <ngx_event.h>
#include <ngx_event_connect.h>
#include <ngx_http.h>

#define BOGTRAP_ANSWER 256

typedef struct {
    ngx_flag_t   enable;
    ngx_msec_t   timeout;
    ngx_addr_t  *gate;
    ngx_str_t    key;
    ngx_str_t    link;
} ngx_http_bogtrap_conf_t;

typedef struct {
    ngx_http_request_t      *request;
    ngx_peer_connection_t    peer;
    ngx_buf_t               *out;
    u_char                   answer[BOGTRAP_ANSWER];
    size_t                   length;
    ngx_uint_t               status;
    unsigned                 done:1;
} ngx_http_bogtrap_ctx_t;

static ngx_int_t ngx_http_bogtrap_init(ngx_conf_t *cf);
static void *ngx_http_bogtrap_create_conf(ngx_conf_t *cf);
static char *ngx_http_bogtrap_merge_conf(ngx_conf_t *cf, void *parent, void *child);
static char *ngx_http_bogtrap_gate(ngx_conf_t *cf, ngx_command_t *cmd, void *conf);
static char *ngx_http_bogtrap_value(ngx_conf_t *cf, ngx_command_t *cmd, void *conf);

static ngx_http_output_header_filter_pt  ngx_http_next_header_filter;

#define BOGTRAP_ANYWHERE  NGX_HTTP_MAIN_CONF|NGX_HTTP_SRV_CONF|NGX_HTTP_LOC_CONF

static ngx_command_t  ngx_http_bogtrap_commands[] = {
    { ngx_string("bogtrap"), BOGTRAP_ANYWHERE|NGX_CONF_FLAG, ngx_conf_set_flag_slot,
      NGX_HTTP_LOC_CONF_OFFSET, offsetof(ngx_http_bogtrap_conf_t, enable), NULL },
    { ngx_string("bogtrap_gate"), BOGTRAP_ANYWHERE|NGX_CONF_TAKE1, ngx_http_bogtrap_gate,
      NGX_HTTP_LOC_CONF_OFFSET, 0, NULL },
    { ngx_string("bogtrap_timeout"), BOGTRAP_ANYWHERE|NGX_CONF_TAKE1, ngx_conf_set_msec_slot,
      NGX_HTTP_LOC_CONF_OFFSET, offsetof(ngx_http_bogtrap_conf_t, timeout), NULL },
    { ngx_string("bogtrap_key"), BOGTRAP_ANYWHERE|NGX_CONF_TAKE1, ngx_http_bogtrap_value,
      NGX_HTTP_LOC_CONF_OFFSET, offsetof(ngx_http_bogtrap_conf_t, key), NULL },
    { ngx_string("bogtrap_link"), BOGTRAP_ANYWHERE|NGX_CONF_TAKE1, ngx_http_bogtrap_value,
      NGX_HTTP_LOC_CONF_OFFSET, offsetof(ngx_http_bogtrap_conf_t, link), NULL },
    ngx_null_command
};

static ngx_http_module_t  ngx_http_bogtrap_module_ctx = {
    NULL, ngx_http_bogtrap_init, NULL, NULL, NULL, NULL,
    ngx_http_bogtrap_create_conf, ngx_http_bogtrap_merge_conf
};

ngx_module_t  ngx_http_bogtrap_module = {
    NGX_MODULE_V1, &ngx_http_bogtrap_module_ctx, ngx_http_bogtrap_commands, NGX_HTTP_MODULE,
    NULL, NULL, NULL, NULL, NULL, NULL, NULL, NGX_MODULE_V1_PADDING
};


/* ---- the question ---- */

static void
ngx_http_bogtrap_close(ngx_http_bogtrap_ctx_t *ctx)
{
    if (ctx->peer.connection) {
        ngx_close_connection(ctx->peer.connection);
        ctx->peer.connection = NULL;
    }
}

static void
ngx_http_bogtrap_cleanup(void *data)
{
    ngx_http_bogtrap_close(data);
}

/* status 0: no answer. Continues the request where it waited. */
static void
ngx_http_bogtrap_finish(ngx_http_bogtrap_ctx_t *ctx, ngx_uint_t status)
{
    ngx_connection_t    *c = ctx->request->connection;
    ngx_http_request_t  *r = ctx->request;

    if (status != 200 && status != 403) {
        ngx_log_error(NGX_LOG_WARN, c->log, 0, "bogtrap: no usable answer from the gate (%ui), let in", status);
    }
    ctx->status = status;
    ctx->done = 1;
    ngx_http_bogtrap_close(ctx);

    r->read_event_handler = ngx_http_block_reading;
    r->write_event_handler = ngx_http_core_run_phases;
    ngx_http_core_run_phases(r);
    ngx_http_run_posted_requests(c);
}

static void
ngx_http_bogtrap_write(ngx_event_t *wev)
{
    ssize_t                  n;
    ngx_connection_t        *c = wev->data;
    ngx_http_bogtrap_ctx_t  *ctx = c->data;

    if (wev->timedout) {
        ngx_http_bogtrap_finish(ctx, 0);
        return;
    }
    while (ctx->out->pos < ctx->out->last) {
        n = ngx_send(c, ctx->out->pos, ctx->out->last - ctx->out->pos);
        if (n == NGX_AGAIN) {
            if (ngx_handle_write_event(wev, 0) != NGX_OK) {
                ngx_http_bogtrap_finish(ctx, 0);
            }
            return;
        }
        if (n <= 0) {
            ngx_http_bogtrap_finish(ctx, 0);
            return;
        }
        ctx->out->pos += n;
    }
    if (wev->timer_set) {
        ngx_del_timer(wev);
    }
    if (ngx_handle_write_event(wev, 0) != NGX_OK) {
        ngx_http_bogtrap_finish(ctx, 0);
    }
}

static void
ngx_http_bogtrap_read(ngx_event_t *rev)
{
    ssize_t                  n;
    ngx_int_t                status;
    ngx_connection_t        *c = rev->data;
    ngx_http_bogtrap_ctx_t  *ctx = c->data;

    if (rev->timedout) {
        ngx_http_bogtrap_finish(ctx, 0);
        return;
    }
    /* "HTTP/1.1 200" is all that matters */
    while (ctx->length < 12) {
        n = ngx_recv(c, ctx->answer + ctx->length, BOGTRAP_ANSWER - ctx->length);
        if (n == NGX_AGAIN) {
            if (ngx_handle_read_event(rev, 0) != NGX_OK) {
                ngx_http_bogtrap_finish(ctx, 0);
            }
            return;
        }
        if (n <= 0) {
            ngx_http_bogtrap_finish(ctx, 0);
            return;
        }
        ctx->length += n;
    }
    status = ngx_strncmp(ctx->answer, "HTTP/1.", 7) == 0 ? ngx_atoi(ctx->answer + 9, 3) : NGX_ERROR;
    ngx_http_bogtrap_finish(ctx, status == NGX_ERROR ? 0 : (ngx_uint_t) status);
}

static ngx_table_elt_t *
ngx_http_bogtrap_header(ngx_http_request_t *r, const char *name, size_t len)
{
    ngx_uint_t        i;
    ngx_list_part_t  *part = &r->headers_in.headers.part;
    ngx_table_elt_t  *h = part->elts;

    for (i = 0; /* void */ ; i++) {
        if (i >= part->nelts) {
            if (part->next == NULL) {
                return NULL;
            }
            part = part->next;
            h = part->elts;
            i = 0;
        }
        if (h[i].key.len == len && ngx_strncasecmp(h[i].key.data, (u_char *) name, len) == 0) {
            return &h[i];
        }
    }
}

/* nginx refuses line ends and zeros in headers and addresses, so values can be copied as they are. */
static ngx_buf_t *
ngx_http_bogtrap_question(ngx_http_request_t *r, ngx_http_bogtrap_conf_t *conf)
{
    size_t            len;
    ngx_buf_t        *b;
    ngx_uint_t        i;
    ngx_str_t         value[8];
    ngx_table_elt_t  *h;

    static struct { const char *name; size_t max; }  fields[8] = {
        { "X-Forwarded-For", 64 }, { "X-Forwarded-Method", 32 }, { "X-Forwarded-Uri", 1024 },
        { "X-Forwarded-Host", 256 }, { "X-Bogtrap-Key", 256 }, { "User-Agent", 512 },
        { "Authorization", 4096 }, { "X-Api-Key", 1024 }
    };

    ngx_memzero(value, sizeof(value));
    value[0] = r->connection->addr_text;
    value[1] = r->method_name;
    value[2] = r->unparsed_uri;
    value[3] = r->headers_in.server;
    value[4] = conf->key;
    if (r->headers_in.user_agent) {
        value[5] = r->headers_in.user_agent->value;
    }
    if (r->headers_in.authorization) {
        value[6] = r->headers_in.authorization->value;
    }
    h = ngx_http_bogtrap_header(r, "X-Api-Key", sizeof("X-Api-Key") - 1);
    if (h) {
        value[7] = h->value;
    }

    len = sizeof("GET /check HTTP/1.1\r\nHost: gate\r\nConnection: close\r\nSec-Fetch-Site: cross-site\r\n\r\n");
    for (i = 0; i < 8; i++) {
        value[i].len = ngx_min(value[i].len, fields[i].max);
        len += ngx_strlen(fields[i].name) + value[i].len + sizeof(": \r\n");
    }
    b = ngx_create_temp_buf(r->pool, len);
    if (b == NULL) {
        return NULL;
    }
    b->last = ngx_sprintf(b->last, "GET /check HTTP/1.1\r\nHost: gate\r\nConnection: close\r\n");
    for (i = 0; i < 8; i++) {
        if (value[i].len) {
            b->last = ngx_sprintf(b->last, "%s: %V\r\n", fields[i].name, &value[i]);
        }
    }
    h = ngx_http_bogtrap_header(r, "Sec-Fetch-Site", sizeof("Sec-Fetch-Site") - 1);
    if (h && h->value.len == sizeof("cross-site") - 1
        && ngx_strncmp(h->value.data, "cross-site", sizeof("cross-site") - 1) == 0)
    {
        b->last = ngx_sprintf(b->last, "Sec-Fetch-Site: cross-site\r\n");
    }
    *b->last++ = '\r';
    *b->last++ = '\n';
    return b;
}

static ngx_int_t
ngx_http_bogtrap_handler(ngx_http_request_t *r)
{
    ngx_int_t                 rc;
    ngx_connection_t         *c;
    ngx_pool_cleanup_t       *cln;
    ngx_http_bogtrap_ctx_t   *ctx;
    ngx_http_bogtrap_conf_t  *conf;

    conf = ngx_http_get_module_loc_conf(r, ngx_http_bogtrap_module);
    if (!conf->enable || r != r->main || r->internal) {
        return NGX_DECLINED;
    }
    ctx = ngx_http_get_module_ctx(r, ngx_http_bogtrap_module);
    if (ctx) {
        if (!ctx->done) {
            return NGX_AGAIN;
        }
        return ctx->status == 403 ? NGX_HTTP_FORBIDDEN : NGX_DECLINED;
    }

    ctx = ngx_pcalloc(r->pool, sizeof(ngx_http_bogtrap_ctx_t));
    cln = ngx_pool_cleanup_add(r->pool, 0);
    if (ctx == NULL || cln == NULL) {
        return NGX_HTTP_INTERNAL_SERVER_ERROR;
    }
    cln->handler = ngx_http_bogtrap_cleanup;
    cln->data = ctx;
    ctx->request = r;
    ctx->out = ngx_http_bogtrap_question(r, conf);
    if (ctx->out == NULL) {
        return NGX_HTTP_INTERNAL_SERVER_ERROR;
    }
    ngx_http_set_ctx(r, ctx, ngx_http_bogtrap_module);

    ctx->peer.sockaddr = conf->gate->sockaddr;
    ctx->peer.socklen = conf->gate->socklen;
    ctx->peer.name = &conf->gate->name;
    ctx->peer.get = ngx_event_get_peer;
    ctx->peer.log = r->connection->log;
    ctx->peer.log_error = NGX_ERROR_ERR;

    rc = ngx_event_connect_peer(&ctx->peer);
    if (rc != NGX_OK && rc != NGX_AGAIN) {
        ngx_http_bogtrap_close(ctx);
        ctx->done = 1;
        ngx_log_error(NGX_LOG_WARN, r->connection->log, 0, "bogtrap: cannot reach the gate, let in");
        return NGX_DECLINED;
    }
    c = ctx->peer.connection;
    c->data = ctx;
    c->read->handler = ngx_http_bogtrap_read;
    c->write->handler = ngx_http_bogtrap_write;
    /* one clock for the whole answer */
    ngx_add_timer(c->read, conf->timeout);

    /* notice it when the visitor leaves */
    r->read_event_handler = ngx_http_test_reading;
    r->write_event_handler = ngx_http_request_empty_handler;
    if (ngx_handle_read_event(r->connection->read, 0) != NGX_OK) {
        return NGX_HTTP_INTERNAL_SERVER_ERROR;
    }
    if (rc == NGX_OK) {
        /* connected at once: send from the event loop, not from inside this phase */
        ngx_post_event(c->write, &ngx_posted_events);
    }
    return NGX_AGAIN;
}


/* ---- the hint ---- */

static ngx_int_t
ngx_http_bogtrap_header_filter(ngx_http_request_t *r)
{
    ngx_table_elt_t          *h;
    ngx_http_bogtrap_conf_t  *conf = ngx_http_get_module_loc_conf(r, ngx_http_bogtrap_module);

    if (conf->enable && conf->link.len && r == r->main && r->headers_out.status == NGX_HTTP_OK
        && r->headers_out.content_type.len >= 9
        && ngx_strncasecmp(r->headers_out.content_type.data, (u_char *) "text/html", 9) == 0)
    {
        h = ngx_list_push(&r->headers_out.headers);
        if (h == NULL) {
            return NGX_ERROR;
        }
        h->hash = 1;
        h->next = NULL;
        ngx_str_set(&h->key, "Link");
        h->value = conf->link;
    }
    return ngx_http_next_header_filter(r);
}


/* ---- configuration ---- */

static ngx_int_t
ngx_http_bogtrap_init(ngx_conf_t *cf)
{
    ngx_http_handler_pt        *h;
    ngx_http_core_main_conf_t  *cmcf = ngx_http_conf_get_module_main_conf(cf, ngx_http_core_module);

    h = ngx_array_push(&cmcf->phases[NGX_HTTP_PREACCESS_PHASE].handlers);
    if (h == NULL) {
        return NGX_ERROR;
    }
    *h = ngx_http_bogtrap_handler;
    ngx_http_next_header_filter = ngx_http_top_header_filter;
    ngx_http_top_header_filter = ngx_http_bogtrap_header_filter;
    return NGX_OK;
}

static ngx_addr_t *
ngx_http_bogtrap_resolve(ngx_conf_t *cf, ngx_str_t *text)
{
    ngx_url_t  u;

    ngx_memzero(&u, sizeof(ngx_url_t));
    u.url = *text;
    u.default_port = 7001;
    if (ngx_parse_url(cf->pool, &u) != NGX_OK || u.naddrs == 0) {
        ngx_conf_log_error(NGX_LOG_EMERG, cf, 0, "bogtrap_gate: %s in \"%V\"", u.err ? u.err : "no address", text);
        return NULL;
    }
    return &u.addrs[0];
}

static char *
ngx_http_bogtrap_gate(ngx_conf_t *cf, ngx_command_t *cmd, void *conf)
{
    ngx_str_t                *value = cf->args->elts;
    ngx_http_bogtrap_conf_t  *bcf = conf;

    if (bcf->gate) {
        return "is duplicate";
    }
    bcf->gate = ngx_http_bogtrap_resolve(cf, &value[1]);
    return bcf->gate ? NGX_CONF_OK : NGX_CONF_ERROR;
}

/* The values end up in headers: refuse what does not belong there. */
static char *
ngx_http_bogtrap_value(ngx_conf_t *cf, ngx_command_t *cmd, void *conf)
{
    size_t      i;
    u_char     *p;
    ngx_str_t  *value = cf->args->elts;
    ngx_str_t  *field = (ngx_str_t *) ((char *) conf + cmd->offset);

    if (field->data) {
        return "is duplicate";
    }
    for (i = 0; i < value[1].len; i++) {
        if (value[1].data[i] <= ' ' || value[1].data[i] >= 0x7f || ngx_strchr("<>\"", value[1].data[i])) {
            return "has a character that is not allowed";
        }
    }
    if (cmd->offset != offsetof(ngx_http_bogtrap_conf_t, link)) {
        *field = value[1];
        return NGX_CONF_OK;
    }
    if (value[1].len == 0 || value[1].data[0] != '/') {
        return "must start with a slash";
    }
    field->data = ngx_pnalloc(cf->pool, value[1].len + sizeof("<>; rel=\"archives\""));
    if (field->data == NULL) {
        return NGX_CONF_ERROR;
    }
    p = ngx_sprintf(field->data, "<%V>; rel=\"archives\"", &value[1]);
    field->len = p - field->data;
    return NGX_CONF_OK;
}

static void *
ngx_http_bogtrap_create_conf(ngx_conf_t *cf)
{
    ngx_http_bogtrap_conf_t  *conf = ngx_pcalloc(cf->pool, sizeof(ngx_http_bogtrap_conf_t));

    if (conf) {
        conf->enable = NGX_CONF_UNSET;
        conf->timeout = NGX_CONF_UNSET_MSEC;
    }
    return conf;
}

static char *
ngx_http_bogtrap_merge_conf(ngx_conf_t *cf, void *parent, void *child)
{
    ngx_str_t                 gate = ngx_string("127.0.0.1:7001");
    ngx_http_bogtrap_conf_t  *prev = parent;
    ngx_http_bogtrap_conf_t  *conf = child;

    ngx_conf_merge_value(conf->enable, prev->enable, 0);
    ngx_conf_merge_msec_value(conf->timeout, prev->timeout, 250);
    ngx_conf_merge_str_value(conf->key, prev->key, "");
    ngx_conf_merge_str_value(conf->link, prev->link, "");
    if (conf->gate == NULL) {
        conf->gate = prev->gate;
    }
    if (conf->gate == NULL && conf->enable) {
        conf->gate = ngx_http_bogtrap_resolve(cf, &gate);
        if (conf->gate == NULL) {
            return NGX_CONF_ERROR;
        }
    }
    return NGX_CONF_OK;
}
