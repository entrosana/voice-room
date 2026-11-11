# HS256 LiveKit tokens for the throwaway dev server (keys devkey/secret, --dev mode).
import base64, hashlib, hmac, json, sys, time
def b64(b): return base64.urlsafe_b64encode(b).rstrip(b"=").decode()
def token(identity, name, video):
    now = int(time.time())
    head = b64(json.dumps({"alg": "HS256", "typ": "JWT"}).encode())
    body = b64(json.dumps({"iss": "devkey", "sub": identity, "name": name, "nbf": now - 10, "exp": now + 1800, "video": video}).encode())
    sig = b64(hmac.new(b"secret", f"{head}.{body}".encode(), hashlib.sha256).digest())
    return f"{head}.{body}.{sig}"
room = "apptest"
pub = {"room": room, "roomJoin": True, "canPublish": True, "canSubscribe": True, "canPublishSources": ["microphone"]}
out = {"app": token("android-test", "Android Test", pub), "peer": token("web-peer", "Web Peer", pub),
       "admin": token("admin", "admin", {"room": room, "roomAdmin": True, "roomList": True})}
json.dump(out, open(sys.argv[1], "w"))
