# A LiveKit access token for the dev server's built-in key pair (devkey/secret, public, bench only).
#   token.py IDENTITY ROOM
import base64, hashlib, hmac, json, sys, time

def b64(b):
    return base64.urlsafe_b64encode(b).rstrip(b"=").decode()

identity, room = sys.argv[1], sys.argv[2]
now = int(time.time())
head = {"alg": "HS256", "typ": "JWT"}
body = {"iss": "devkey", "sub": identity, "name": identity, "nbf": now - 10, "exp": now + 3600,
        "video": {"room": room, "roomJoin": True, "canPublish": True, "canSubscribe": True}}
msg = b64(json.dumps(head, separators=(",", ":")).encode()) + "." + b64(json.dumps(body, separators=(",", ":")).encode())
print(msg + "." + b64(hmac.new(b"secret", msg.encode(), hashlib.sha256).digest()))
