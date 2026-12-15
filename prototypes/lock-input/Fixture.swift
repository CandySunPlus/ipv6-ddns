// Only the offline runner builds this file. Upstream.swift supplies the actual
// pinned auth functions, not a reimplementation of the passcode comparison.
import Foundation

struct HostResponse {
    let status: Int
    let cookie: String?
    static func error(_ ignored: String, status: Int, authRequired: Bool = false) -> Self {
        Self(status: status, cookie: nil)
    }
    static func json(_ value: [String: Bool], status: Int, extraHeaders: [String:String]) throws -> Self {
        Self(status: status, cookie: extraHeaders["Set-Cookie"])
    }
}
struct HTTPRequest { let headers: [String:String] }
enum JSONObject {
    static func decode(_ data: Data) throws -> [String:Any] {
        try JSONSerialization.jsonObject(with: data) as? [String:Any] ?? [:]
    }
}

final class Counter: MockHelper {
    var count = 0
    var available = true
    func accept(_ event: Probe) -> Bool {
        guard available else { return false }
        count += 1
        return true
    }
}

final class Fixture {
    let owner = Console(uid: 501, auditSession: 12, graphicalSession: 8)
    let other = Console(uid: 501, auditSession: 13, graphicalSession: 9)
    let host: PinnedAuth
    let bridge: String
    let helper = Counter()
    var authenticated = false
    var offered = false
    var now: UInt64 = 1000
    let monitor = ConsoleMonitor()
    var approval = Approval.absent
    var evidence: Evidence?
    func snapshot() -> Evidence? {
        guard var item = evidence else { return nil }
        item.approved = approval.permits(localConsent: item.approved)
        item.surface = monitor.surface
        item.foreground = monitor.foreground
        return item
    }
    var channel: Channel?
    var window: Window?
    var next: UInt64 = 0
    init(token: String, bridge: String) {
        host = PinnedAuth(token: token)
        self.bridge = bridge
    }
    func stop() {
        window?.revoke()
        channel?.disconnect()
        offered = false
        authenticated = false
    }
    func run(_ input: [String:String]) -> String {
        switch input["step"] {
        case "auth", "offer":
            guard DirectNetworkConfig.constantTimeEqual(input["bridge"] ?? "", bridge),
                  host.originMatches(input["origin"], expected: "http://127.0.0.1:17777")
            else { stop(); return "403" }
            if input["step"] == "auth" {
                stop()
                let reply = host.completeDirectAuth(body: Data((input["body"] ?? "").utf8), peerIP: "::1")
                authenticated = reply.status == 200 && reply.cookie != nil
                return String(reply.status)
            }
            guard authenticated, !offered, host.isDirectAuthenticated(
                HTTPRequest(headers: ["cookie": input["cookie"] ?? ""])) else {
                stop()
                return "401"
            }
            offered = true
            return "200"
        case "connected":
            guard authenticated, offered, channel == nil else { stop(); return "denied" }
            channel = Channel(owner: owner)
            monitor.change(.foreground(owner))
            evidence = Evidence(foreground: owner, surface: .desktop, transportLive: true,
                                publicationValid: true, observedAt: now)
        case "approved": approval = .enabled
        case "pending": approval = .pending; window?.revoke()
        case "unregistered": approval = .absent; window?.revoke()
        case "localApproval": evidence?.approved = true
        case "trustedProcess": evidence?.pinnedPeer = true
        case "control": evidence?.controlAllowed = true
        case "lock": monitor.change(.locked(owner))
        case "arm":
            guard let channel, window == nil else { stop(); return "denied" }
            window = Window(channel: channel, helper: helper, inspect: { [weak self] in self?.snapshot() },
                            clock: { [weak self] in self?.now ?? 0 })
            monitor.active = window
            return window == nil ? "denied" : "armed"
        case "probe", "wrongChannel", "repeat":
            guard let channel, let window else { return "denied" }
            let source = input["step"] == "wrongChannel" ? Channel(owner: owner) : channel
            let prior = helper.count
            let ok = window.send(.synthetic, from: source, number: input["step"] == "repeat" ? 0 : next)
            precondition(helper.count == prior + (ok ? 1 : 0))
            if ok { next += 1 }
            return ok ? "accepted" : "denied"
        case "lost": evidence?.transportLive = false; window?.revoke()
        case "switch": monitor.change(.foreground(other))
        case "otherUser": monitor.change(.foreground(Console(uid: 502, auditSession: 12, graphicalSession: 8)))
        case "return": monitor.change(.foreground(owner))
        case "logout": monitor.change(.foreground(nil))
        case "unlock": monitor.change(.unlock)
        case "relock": monitor.change(.locked(owner))
        case "secureField": monitor.change(.secureField)
        case "unknown": monitor.change(.missingEvents)
        case "lastInstant": now += 14999; evidence?.observedAt = now
        case "tick": now += 1; evidence?.observedAt = now
        case "future": evidence?.observedAt = now + 1
        case "untrusted": evidence?.pinnedPeer = false; window?.revoke()
        case "readOnly": evidence?.controlAllowed = false; window?.revoke()
        case "mismatch": evidence?.publicationValid = false; window?.revoke()
        case "gap": evidence?.uninterrupted = false; window?.revoke()
        case "noEvidence": evidence = nil
        case "stale": now += 251
        case "expired": now += 15000; evidence?.observedAt = now
        case "rollback": now -= 1; evidence?.observedAt = now
        case "failed": helper.available = false
        case "revoke": window?.revoke()
        case "disconnect": stop()
        case "count": return String(helper.count)
        default: stop(); return "denied"
        }
        return "ok"
    }
}

@main
enum Driver {
    static func main() {
        guard let token = readLine(), let bridge = readLine(), token.count == 32, bridge.count == 32 else { return }
        let f = Fixture(token: token, bridge: bridge)
        while let line = readLine(), let input = try? JSONDecoder().decode([String:String].self, from: Data(line.utf8)) {
            FileHandle.standardOutput.write(Data((f.run(input) + "\n").utf8))
        }
    }
}
