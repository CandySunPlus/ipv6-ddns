"""No real input events, HTTP listeners, network clients, or machine configuration."""
import json
import secrets
import ssl
import subprocess
import time
import unittest
from http.cookies import SimpleCookie
from types import SimpleNamespace
from unittest.mock import patch

from aiohttp import web
from multidict import CIMultiDict
import direct

HOST = "lock.example.test"
LOCAL = "https://" + HOST + ":8443"
work = None


def prepare():
    for name in (HOST, "viewer", "other"):
        subprocess.run(["openssl", "req", "-newkey", "rsa:2048", "-nodes", "-x509", "-days", "1",
                        "-subj", "/CN=" + name, "-addext", "subjectAltName=DNS:" + name,
                        "-out", name + ".crt", "-keyout", name + ".key"], cwd=work, check=True,
                       stderr=subprocess.DEVNULL)


class Wire:
    def __init__(self, args, identity="viewer"):
        server, _ = direct.tls(args, HOST)
        client = ssl.SSLContext(ssl.PROTOCOL_TLS_CLIENT)
        client.load_verify_locations(cafile=args.cert)
        if identity:
            client.load_cert_chain(work / (identity + ".crt"), work / (identity + ".key"))
        ci, co, si, so = [ssl.MemoryBIO() for _ in range(4)]
        self.client = client.wrap_bio(ci, co, server_hostname=HOST)
        self.server = server.wrap_bio(si, so, server_side=True)
        self.co, self.si = co, si
        done = set()
        for _ in range(10):
            for peer, outgoing, incoming in [(self.client, co, si), (self.server, so, ci)]:
                if peer not in done:
                    try:
                        peer.do_handshake()
                        done.add(peer)
                    except ssl.SSLWantReadError:
                        pass
                if outgoing.pending:
                    incoming.write(outgoing.read())
            if len(done) == 2 and self.server.getpeercert() and self.server.version() == "TLSv1.3":
                return
        raise RuntimeError("incomplete handshake")

    def transfer(self, data):
        self.client.write(json.dumps(data).encode())
        self.si.write(self.co.read())
        return json.loads(self.server.read(16384))


class Reply:
    def __init__(self, status, cookie=None):
        self.status = status
        self.cookies = SimpleCookie()
        self.headers = {"Content-Type": "application/json"}
        if cookie:
            self.cookies["tr_direct"] = cookie

    async def __aenter__(self):
        return self

    async def __aexit__(self, *args):
        pass

    async def read(self):
        return b'{"sdp":"a=candidate:1 1 udp 10 127.0.0.1 18000 typ host generation 0"}'


class Link:
    def __init__(self):
        self.token = secrets.token_hex(16)
        self.bridge = secrets.token_hex(16)
        self.args = SimpleNamespace(cert=work / (HOST + ".crt"), key=work / (HOST + ".key"),
                                    client_ca=work / "viewer.crt", https=8443, udp=8443,
                                    backend=17777, bridge=self.bridge)
        self.wire = Wire(self.args)
        self.gate = direct.Gateway(HOST, "::1", self.args, self)
        self.gate.expiry = time.time() + 60
        self.gate.deadline = time.monotonic() + 60
        self.proc = subprocess.Popen([work / "fixture"], stdin=-1, stdout=-1, text=True)
        self.proc.stdin.write(self.token + "\n" + self.bridge + "\n")

    def step(self, step, **kwargs):
        self.proc.stdin.write(json.dumps(dict(step=step, **kwargs)) + "\n")
        self.proc.stdin.flush()
        answer = self.proc.stdout.readline().strip()
        if not answer:
            raise RuntimeError("fixture closed")
        return answer

    def close(self):
        self.gate.close()
        self.proc.stdin.close()
        self.proc.stdout.close()
        self.proc.wait(timeout=3)

    def request(self, method, url, *, headers, data, allow_redirects):
        # Adapter for the gateway's loopback HTTP client, not a listening service.
        action = url.rsplit("/", 1)[1]
        status = int(self.step(action, bridge=headers.get("X-DDNS-Bridge", ""),
                               origin=headers["Origin"], cookie=headers.get("Cookie", ""),
                               body=data.decode()))
        return Reply(status, self.token if action == "auth" and status == 200 else None)

    async def post(self, action, *, token="", cookie="", origin=LOCAL, wire=None):
        wire = wire or self.wire
        if wire is not self.wire:
            self.step("disconnect")
            raise web.HTTPForbidden()
        msg = wire.transfer(dict(path="/api/" + action, body={"token": token} if token else {},
                                 cookie=cookie, origin=origin))

        async def read():
            return json.dumps(msg["body"]).encode()

        req = SimpleNamespace(path=msg["path"], raw_path=msg["path"], query_string="", method="POST",
                              headers=CIMultiDict(Host=HOST + ":8443", Origin=msg["origin"]),
                              read=read, content_type="application/json", remote="::1",
                              cookies={"__Host-tr_direct": msg["cookie"]})
        link = self

        class Media:
            def __init__(self, ip, port, peer, local, valid):
                if not valid() or link.step("connected") != "ok":
                    raise RuntimeError("no authenticated offer")

            def close(self):
                link.step("disconnect")

        with patch.object(direct, "Media", Media):
            return await self.gate.handle(req)


class Chain(unittest.IsolatedAsyncioTestCase):
    def link(self):
        link = Link()
        self.addCleanup(link.close)
        return link

    async def authorize(self, omit=None):
        link = self.link()
        reply = await link.post("auth", token=link.token)
        self.assertEqual(reply.status, 200)
        cookie = reply.cookies["__Host-tr_direct"]
        self.assertTrue(cookie["secure"] and cookie["httponly"])
        answer = await link.post("offer", cookie=cookie.value)
        self.assertEqual(answer.status, 200)
        self.assertIn("::1 8443 typ host", json.loads(answer.body)["sdp"])
        for step in ["approved", "localApproval", "trustedProcess", "control", "lock"]:
            if step != omit:
                self.assertEqual(link.step(step), "ok")
        return link

    async def test_real_tls_rejects_absent_or_untrusted_client(self):
        link = self.link()
        for identity in (None, "other"):
            with self.assertRaises(ssl.SSLError):
                Wire(link.args, identity)
        self.assertEqual(link.step("probe"), "denied")

    async def test_auth_boundary(self):
        link = self.link()
        with self.assertRaises(web.HTTPForbidden):
            await link.post("auth", token=link.token, origin="https://other.example.test")
        for status in [401] * 5 + [429]:
            self.assertEqual((await link.post("auth", token=secrets.token_hex(16))).status, status)
        self.assertEqual((await link.post("offer", cookie=link.token)).status, 401)
        link = self.link()
        link.gate.bridge = secrets.token_hex(16)
        self.assertEqual((await link.post("auth", token=link.token)).status, 403)
        link = self.link()
        await link.post("auth", token=link.token)
        self.assertEqual((await link.post("offer", cookie=secrets.token_hex(16))).status, 401)
        link = self.link()
        await link.post("auth", token=link.token)
        with self.assertRaises(web.HTTPForbidden):
            await link.post("offer", cookie=link.token, wire=Wire(link.args))
        self.assertEqual(link.step("probe"), "denied")

    async def test_positive_then_gateway_close(self):
        link = await self.authorize()
        self.assertEqual(link.step("probe"), "denied")
        self.assertEqual(link.step("arm"), "armed")
        for _ in range(2):
            self.assertEqual(link.step("probe"), "accepted")
        link.gate.close()
        self.assertEqual(link.step("probe"), "denied")
        self.assertEqual(link.step("count"), "2")

    async def test_no_implicit_approval(self):
        for omit in ["approved", "localApproval", "trustedProcess", "control", "lock"]:
            with self.subTest(omit=omit):
                link = await self.authorize(omit)
                self.assertEqual(link.step("arm"), "denied")
                link.step(omit)
                self.assertEqual(link.step("arm"), "denied")
                self.assertEqual(link.step("count"), "0")

    async def test_expiry_and_reconnect(self):
        link = await self.authorize()
        self.assertEqual(link.step("arm"), "armed")
        link.step("lastInstant")
        self.assertEqual(link.step("probe"), "accepted")
        link.step("tick")
        self.assertEqual(link.step("probe"), "denied")
        link.step("disconnect")
        self.assertEqual(link.step("connected"), "denied")
        self.assertEqual(link.step("count"), "1")
        fresh = await self.authorize()
        self.assertEqual(fresh.step("probe"), "denied")
        self.assertEqual(fresh.step("arm"), "armed")
        self.assertEqual(fresh.step("probe"), "accepted")

    async def test_no_revival_between_events(self):
        for loss in ["switch", "unlock", "logout", "unknown", "unregistered", "readOnly", "untrusted"]:
            with self.subTest(loss=loss):
                link = await self.authorize()
                self.assertEqual(link.step("arm"), "armed")
                for change in [loss, "control", "trustedProcess", "approved"]:
                    link.step(change)
                for change in ["return", "lock"] if loss in ("switch", "unlock", "logout", "unknown") else []:
                    link.step(change)
                self.assertEqual(link.step("probe"), "denied")
                self.assertEqual(link.step("count"), "0")

    async def test_ordinary_secure_field_never_arms(self):
        link = await self.authorize("lock")
        link.step("secureField")
        self.assertEqual(link.step("arm"), "denied")
        self.assertEqual(link.step("probe"), "denied")

    async def test_revocation_is_terminal(self):
        for reason in ("disconnect lost revoke switch otherUser logout unlock relock secureField "
                       "unknown untrusted readOnly mismatch gap noEvidence stale expired rollback "
                       "failed wrongChannel repeat unregistered pending future").split():
            with self.subTest(reason=reason):
                link = await self.authorize()
                self.assertEqual(link.step("arm"), "armed")
                self.assertEqual(link.step("probe"), "accepted")
                if reason in ("wrongChannel", "repeat"):
                    self.assertEqual(link.step(reason), "denied")
                else:
                    self.assertEqual(link.step(reason), "ok")
                self.assertEqual(link.step("probe"), "denied")
                link.step("lock")
                self.assertEqual(link.step("probe"), "denied")
                self.assertEqual(link.step("count"), "1")
