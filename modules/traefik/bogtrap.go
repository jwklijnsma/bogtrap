// Package traefik is a Traefik middleware that puts Bogtrap in front of a site: it sends the decoy
// paths to the gate, and asks the gate about every other request. When the gate gives no answer in
// time the visitor may in: the site does not depend on the gate.
package traefik

import (
	"context"
	"fmt"
	"io"
	"net"
	"net/http"
	"net/http/httputil"
	"net/url"
	"os"
	"regexp"
	"strings"
	"time"
)

// Config is what goes under plugin.bogtrap.
type Config struct {
	// Check is the private port of the gate, such as http://gate:7001.
	Check string `json:"check,omitempty"`
	// Decoys is the port with the decoys, such as http://gate:7000. Empty: only block.
	Decoys string `json:"decoys,omitempty"`
	// Path is the path of the decoys in the settings of Bogtrap.
	Path string `json:"path,omitempty"`
	// Link adds a header to HTML pages that leads agents to the first decoy.
	Link bool `json:"link,omitempty"`
	// Key is BT_PROXY_KEY of the gate, if it has one.
	Key string `json:"key,omitempty"`
	// Timeout for the check, such as 250ms.
	Timeout string `json:"timeout,omitempty"`
	// Depth is for a proxy or CDN in front of Traefik: 1 takes the last address in
	// X-Forwarded-For, 2 the one before it. 0 takes the address that connects to Traefik.
	Depth int `json:"depth,omitempty"`
}

// CreateConfig has the defaults.
func CreateConfig() *Config {
	return &Config{Check: "http://127.0.0.1:7001", Path: "ops-archive", Link: true, Timeout: "250ms"}
}

type bogtrap struct {
	next   http.Handler
	name   string
	config *Config
	client *http.Client
	decoys http.Handler
}

var validPath = regexp.MustCompile(`^[a-z0-9][a-z0-9-]{2,39}$`)

// New makes the middleware.
func New(_ context.Context, next http.Handler, config *Config, name string) (http.Handler, error) {
	if !validPath.MatchString(config.Path) {
		return nil, fmt.Errorf("bogtrap: path %q: use 3 to 40 lower case letters, digits and dashes", config.Path)
	}
	if config.Depth < 0 {
		return nil, fmt.Errorf("bogtrap: depth cannot be negative")
	}
	timeout, err := time.ParseDuration(config.Timeout)
	if err != nil || timeout <= 0 {
		return nil, fmt.Errorf("bogtrap: timeout %q: use a time such as 250ms", config.Timeout)
	}
	if _, err := address(config.Check); err != nil {
		return nil, err
	}
	b := &bogtrap{next: next, name: name, config: config}
	b.client = &http.Client{
		Timeout:       timeout,
		Transport:     &http.Transport{MaxIdleConnsPerHost: 64, IdleConnTimeout: 30 * time.Second},
		CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse },
	}
	if config.Decoys != "" {
		target, err := address(config.Decoys)
		if err != nil {
			return nil, err
		}
		proxy := httputil.NewSingleHostReverseProxy(target)
		proxy.FlushInterval = -1 // slow answers go out as they come
		b.decoys = proxy
	}
	return b, nil
}

func address(text string) (*url.URL, error) {
	u, err := url.Parse(text)
	if err != nil || (u.Scheme != "http" && u.Scheme != "https") || u.Host == "" {
		return nil, fmt.Errorf("bogtrap: %q is not an address such as http://gate:7001", text)
	}
	return u, nil
}

func (b *bogtrap) ServeHTTP(w http.ResponseWriter, r *http.Request) {
	visitor := b.visitor(r)
	if b.decoys != nil && b.isDecoy(r.URL.Path) {
		// The reverse proxy adds the address of the connection itself, which may be a CDN. The gate
		// must see the visitor last, so that one goes in as the connection.
		if visitor != "" {
			r.RemoteAddr = net.JoinHostPort(visitor, "0")
		}
		r.Header.Del("X-Forwarded-For")
		b.setKey(r.Header)
		b.decoys.ServeHTTP(w, r)
		return
	}
	if visitor != "" && b.refused(r, visitor) {
		http.Error(w, "Forbidden", http.StatusForbidden)
		return
	}
	if b.config.Link {
		w.Header().Add("Link", "</"+b.config.Path+"/>; rel=\"archives\"")
	}
	b.next.ServeHTTP(w, r)
}

func (b *bogtrap) isDecoy(path string) bool {
	prefix := "/" + b.config.Path
	return path == prefix || strings.HasPrefix(path, prefix+"/") || strings.HasPrefix(path, "/.env")
}

func (b *bogtrap) setKey(h http.Header) {
	h.Del("X-Bogtrap-Key")
	if b.config.Key != "" {
		h.Set("X-Bogtrap-Key", b.config.Key)
	}
}

// visitor is the address to judge, empty when it cannot be known.
func (b *bogtrap) visitor(r *http.Request) string {
	text := ""
	if b.config.Depth == 0 {
		host, _, err := net.SplitHostPort(r.RemoteAddr)
		if err != nil {
			return ""
		}
		text = host
	} else {
		entries := strings.Split(strings.Join(r.Header.Values("X-Forwarded-For"), ","), ",")
		if len(entries) < b.config.Depth {
			return ""
		}
		text = strings.TrimSpace(entries[len(entries)-b.config.Depth])
	}
	ip := net.ParseIP(text)
	if ip == nil {
		return ""
	}
	return ip.String()
}

func (b *bogtrap) refused(r *http.Request, visitor string) bool {
	ask, err := http.NewRequest(http.MethodGet, strings.TrimSuffix(b.config.Check, "/")+"/check", nil)
	if err != nil {
		return false
	}
	for _, name := range []string{"User-Agent", "Authorization", "X-Api-Key", "Sec-Fetch-Site"} {
		// Set it empty too: Go would otherwise send a User-Agent of its own.
		ask.Header.Set(name, r.Header.Get(name))
	}
	ask.Header.Set("X-Forwarded-For", visitor)
	ask.Header.Set("X-Forwarded-Method", r.Method)
	ask.Header.Set("X-Forwarded-Host", r.Host)
	ask.Header.Set("X-Forwarded-Uri", r.URL.RequestURI())
	b.setKey(ask.Header)
	answer, err := b.client.Do(ask)
	if err != nil {
		b.warn(err.Error())
		return false
	}
	_, _ = io.Copy(io.Discard, io.LimitReader(answer.Body, 1024))
	_ = answer.Body.Close()
	if answer.StatusCode != http.StatusOK && answer.StatusCode != http.StatusForbidden {
		b.warn(answer.Status)
	}
	return answer.StatusCode == http.StatusForbidden
}

func (b *bogtrap) warn(what string) {
	_, _ = fmt.Fprintf(os.Stderr, "bogtrap (%s): no usable answer from the gate, let in: %s\n", b.name, what)
}
