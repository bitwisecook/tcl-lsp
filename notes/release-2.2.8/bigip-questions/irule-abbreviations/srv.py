import http.server,socketserver
class H(http.server.BaseHTTPRequestHandler):
    protocol_version='HTTP/1.1'
    def do_GET(s): s.send_response(200); s.send_header('Content-Length','3'); s.end_headers(); s.wfile.write(b'ok\n')
    def log_message(s,*a): pass
class S(socketserver.ThreadingMixIn,http.server.HTTPServer): daemon_threads=True; allow_reuse_address=True
S(('192.0.2.80',18228),H).serve_forever()
