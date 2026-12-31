package traefik

import (
	"context"
	"net/http"
	"net/http/httptest"
	"testing"
	"time"
)

// gate refuses 203.0.113.7 and remembers the last question.
func gate(t *testing.T, last *http.Header) *httptest.Server {
	t.Helper()
	return httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		*last = r.Header.Clone()
		if r.URL.Path == "/check" && r.Header.Get("X-Forwarded-For") == "203.0.113.7" {
			w.WriteHeader(http.StatusForbidden)
			return
		}
		if r.URL.Path != "/check" {
			w.WriteHeader(http.StatusTeapot)
		}
	}))
}

func ask(t *testing.T, change func(*Config), path, from string, headers map[string]string) *httptest.ResponseRecorder {
	t.Helper()
	config := CreateConfig()
	change(config)
	site := http.HandlerFunc(func(w http.ResponseWriter, _ *http.Request) { _, _ = w.Write([]byte("site")) })
	handler, err := New(context.Background(), site, config, "test")
	if err != nil {
		t.Fatal(err)
	}
	r := httptest.NewRequest(http.MethodGet, "http://shop.example.net"+path, nil)
	r.RemoteAddr = from + ":4000"
	for name, value := range headers {
		r.Header.Set(name, value)
	}
	w := httptest.NewRecorder()
	handler.ServeHTTP(w, r)
	return w
}

func TestBlocksWhoIsCaught(t *testing.T) {
	var last http.Header
	g := gate(t, &last)
	defer g.Close()
	set := func(c *Config) { c.Check, c.Decoys, c.Key = g.URL, g.URL, "k" }
	if w := ask(t, set, "/", "203.0.113.7", nil); w.Code != http.StatusForbidden {
		t.Fatal("not refused:", w.Code)
	}
	// Somebody else, who claims to be a caught address and to have the key.
	w := ask(t, set, "/a?b=c", "198.51.100.4", map[string]string{"X-Forwarded-For": "203.0.113.7", "X-Bogtrap-Key": "x"})
	if w.Code != http.StatusOK || w.Header().Get("Link") != `</ops-archive/>; rel="archives"` {
		t.Fatal(w.Code, w.Header())
	}
	if last.Get("X-Forwarded-Uri") != "/a?b=c" || last.Get("X-Bogtrap-Key") != "k" || last.Get("User-Agent") != "" {
		t.Fatal(last)
	}
}

func TestSendsDecoysToTheGate(t *testing.T) {
	var last http.Header
	g := gate(t, &last)
	defer g.Close()
	set := func(c *Config) { c.Check, c.Decoys, c.Depth = g.URL, g.URL, 1 }
	headers := map[string]string{"X-Forwarded-For": "203.0.113.9, 198.51.100.4"}
	for path, want := range map[string]int{
		"/ops-archive": 418, "/ops-archive/a/b": 418, "/.env.old": 418, "/ops-archive-2": 200, "/x/ops-archive/": 200,
	} {
		if w := ask(t, set, path, "10.0.0.1", headers); w.Code != want {
			t.Error(path, w.Code)
		}
		if got := last.Get("X-Forwarded-For"); got != "198.51.100.4" {
			t.Error(path, "asked about", got)
		}
	}
}

func TestLetsInWhenTheGateIsAway(t *testing.T) {
	slow := httptest.NewServer(http.HandlerFunc(func(_ http.ResponseWriter, _ *http.Request) { time.Sleep(300 * time.Millisecond) }))
	defer slow.Close()
	for _, check := range []string{"http://127.0.0.1:1", slow.URL} {
		w := ask(t, func(c *Config) { c.Check, c.Timeout = check, "50ms" }, "/", "203.0.113.7", nil)
		if w.Code != http.StatusOK {
			t.Error(check, w.Code)
		}
	}
}

func TestRefusesWrongSettings(t *testing.T) {
	for _, change := range []func(*Config){
		func(c *Config) { c.Path = "../x" },
		func(c *Config) { c.Check = "gate:7001" },
		func(c *Config) { c.Timeout = "soon" },
		func(c *Config) { c.Depth = -1 },
	} {
		config := CreateConfig()
		change(config)
		if _, err := New(context.Background(), nil, config, "test"); err == nil {
			t.Errorf("accepted: %+v", config)
		}
	}
}
