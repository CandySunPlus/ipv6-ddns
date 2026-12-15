"""No real input events, HTTP listeners, network clients, or machine configuration."""
import asyncio
import json
import secrets
import ssl
import subprocess
import time
import unittest
from http.cookies import SimpleCookie
from ipaddress import IPv6Address
from types import SimpleNamespace
from unittest.mock import AsyncMock, patch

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
        # Synthetic GUA-shaped data for the production policy only. Never bound
        # or resolved. Both DDNS IPC and the loop resolver are mocked below.
        address = str(IPv6Address((0x2abc << 112) | secrets.randbits(112)))
        self.gate = direct.Gateway(HOST, address, self.args, self)
        self.gate.expiry = time.time() + 60
        self.gate.deadline = time.monotonic() + 60
        self.proc = subprocess.Popen([work / "fixture"], stdin=-1, stdout=-1, text=True)
        self.proc.stdin.write(self.token + "\n" + self.bridge + "\n")

    async def verify_publication(self, *, stale=False, host=HOST, extra=False, moved=False):
        confirmed = int(time.time()) - (400 if stale else 1)
        ip = self.gate.ip
        if moved:
            ip = str(IPv6Address(int(IPv6Address(ip)) ^ 1))
        pub = dict(domain=host, schema=1, address=ip, confirmed_at=confirmed, expires_at=confirmed+360)
        addresses = [ip, "::1"] if extra else [ip]
        rows = [(0, 0, 0, "", (a, 0, 0, 0)) for a in addresses]
        loop = asyncio.get_running_loop()
        try:
            with patch.object(direct, "read_ddns", AsyncMock(return_value=dict(schema=1, publication=pub))), \
                    patch.object(loop, "getaddrinfo", AsyncMock(return_value=rows)):
                h, addr, expiry = await direct.current("offline")
            direct.check(h == HOST and addr == self.gate.ip and self.gate.valid())
            self.gate.expiry = min(self.gate.expiry, expiry)
            return True
        except ValueError:
            self.gate.close()
            return False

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
        self.assertTrue(await link.verify_publication())
        reply = await link.post("auth", token=link.token)
        self.assertEqual(reply.status, 200)
        cookie = reply.cookies["__Host-tr_direct"]
        self.assertTrue(cookie["secure"] and cookie["httponly"])
        answer = await link.post("offer", cookie=cookie.value)
        self.assertEqual(answer.status, 200)
        self.assertTrue((link.gate.ip + " 8443 typ host") in json.loads(answer.body)["sdp"])
        for step in ["localApproval", "trustedProcess"]:
            if step != omit:
                self.assertEqual(link.step(step), "ok")
        expected = "denied" if omit in ("localApproval", "trustedProcess") else "pending"
        self.assertEqual(link.step("request"), expected)
        for step in ["approved", "control", "lock"]:
            if step != omit:
                self.assertEqual(link.step(step), "ok")
        return link

    async def test_ddns_loss_closes_pinned_channel(self):
        for change in [dict(stale=True), dict(extra=True), dict(moved=True), dict(host="other.example.test")]:
            with self.subTest(change=change):
                link = await self.authorize()
                self.assertEqual(link.step("arm"), "armed")
                self.assertEqual(link.step("probe"), "accepted")
                self.assertFalse(await link.verify_publication(**change))
                self.assertEqual(link.step("probe"), "denied")
                self.assertEqual(link.step("count"), "1")
                with self.assertRaises(web.HTTPServiceUnavailable):
                    await link.post("auth", token=link.token)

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

    async def test_signature_scope(self):
        for reason in ("wrongRole", "oldBuild", "copy", "unsigned", "foreignHelper",
                       "otherAudit", "noRuntime", "libraryException"):
            with self.subTest(reason=reason):
                link = await self.authorize("trustedProcess")
                link.step(reason)
                self.assertEqual(link.step("request"), "denied")
                self.assertEqual(link.step("arm"), "denied")
                self.assertEqual(link.step("probe"), "denied")
                self.assertEqual(link.step("count"), "0")

    async def test_pinned_media_dispatch_and_process_replacement(self):
        link = await self.authorize()
        self.assertEqual(link.step("arm"), "armed")
        for step in ("picture", "unknownData"):
            self.assertEqual(link.step(step), "denied")
        self.assertEqual(link.step("probe"), "accepted")
        link.step("trustedProcess")  # same reviewed build but new audit identities
        self.assertEqual(link.step("probe"), "denied")
        self.assertEqual(link.step("count"), "1")

    async def test_independent_lock_target_required(self):
        for change in ("notificationOnly", "targetChanged", "wrongGeneration", "wrongConsole"):
            with self.subTest(change=change):
                link = await self.authorize()
                link.step(change)
                self.assertEqual(link.step("arm"), "denied")
                self.assertEqual(link.step("count"), "0")

    async def test_removal_failure_still_revokes(self):
        link = await self.authorize()
        self.assertEqual(link.step("arm"), "armed")
        self.assertEqual(link.step("probe"), "accepted")
        self.assertEqual(link.step("removalFailed"), "retryRemoval")
        self.assertEqual(link.step("probe"), "denied")
        self.assertEqual(link.step("unregistered"), "ok")
        self.assertEqual(link.step("count"), "1")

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
                       "failed wrongChannel repeat unregistered pending future targetChanged wrongGeneration wrongConsole").split():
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
