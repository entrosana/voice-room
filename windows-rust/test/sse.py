# A stand-in for the site's join stream (wss-front.mjs /events), for the bench: lets a stream in when its
# proof is not "bad", says hello, writes one join after 3 s and a second one split over two writes, pings.
import http.server, json, sys, time, urllib.parse
class H(http.server.BaseHTTPRequestHandler):
    protocol_version = 'HTTP/1.1'
    def log_message(self, *a): pass
    def do_GET(self):
        u = urllib.parse.urlparse(self.path); q = urllib.parse.parse_qs(u.query)
        g = (q.get('g') or [''])[0]
        print('stream asked, proof', 'bad' if g == 'bad' else ('present' if g else 'missing'), 'after', (q.get('after') or ['-'])[0], flush=True)
        if u.path != '/events' or not g or g == 'bad':
            self.send_response(401); self.send_header('Content-Length', '0'); self.end_headers(); return
        self.send_response(200); self.send_header('Content-Type', 'text/event-stream'); self.send_header('Cache-Control', 'no-store')
        self.send_header('Transfer-Encoding', 'chunked'); self.end_headers()
        def w(s):
            b = s.encode(); self.wfile.write(b'%x\r\n' % len(b) + b + b'\r\n'); self.wfile.flush()
        try:
            w('retry: 5000\n: voice room join events, last 6\n\n'); time.sleep(3)
            w('event: join\ndata: ' + json.dumps({'n': 7, 't': int(time.time()), 'name': 'Stream Sam', 'person': ''}) + '\n\n'); time.sleep(2)
            w('event: join\ndata: {"n": 8, "t": 1, "na'); time.sleep(0.5); w('me": "Stream Tina", "person": ""}\n\n')
            for _ in range(4): time.sleep(5); w(': ping\n\n')
        except Exception as e: print('stream closed by the app:', type(e).__name__, flush=True)
http.server.ThreadingHTTPServer(('127.0.0.1', 18791), H).serve_forever()
