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
    let media = PinnedMedia()
    var pair: Pair?
    var replay = false
    func syntheticPair(_ variant: String) -> Pair {
        let team = "TESTTEAM00"
        let host = Pin(role: .host, team: team, cdhash: String(repeating: "a", count: 40))
        let helper = Pin(role: .helper, team: team, cdhash: String(repeating: "b", count: 40))
        let otherTeam = Pin(role: .helper, team: "OTHERORG00", cdhash: helper.cdhash)
        let old = Pin(role: .host, team: team, cdhash: String(repeating: "c", count: 40))
        let actual = variant == "wrongRole" ? helper : (variant == "oldBuild" ? old : host)
        return Pair(
            host: Peer(process: UUID(), pin: actual, signatureValid: variant != "unsigned",
                       canonicalInstall: variant != "copy", hardened: true, libraryException: false,
                       console: variant == "otherAudit" ? other : owner),
            helper: Peer(process: UUID(), pin: variant == "foreignHelper" ? otherTeam : helper,
                         signatureValid: true, canonicalInstall: true, hardened: variant != "noRuntime",
                         libraryException: variant == "libraryException", console: nil),
            expectedHost: host, expectedHelper: helper)
    }
    func connect() -> Bool {
        guard authenticated, offered, channel == nil, !media.closed else { return false }
        media.didStart = { [weak self] in
            guard let self else { return }
            let source = Channel(owner: owner)
            channel = source
            monitor.change(.foreground(owner))
            evidence = Evidence(foreground: owner, surface: .desktop, transportLive: true,
                                publicationValid: true, observedAt: now)
            media.controls.receive = { [weak self] in self?.deliver(source) }
        }
        media.didFinish = { [weak self] in self?.stop() }
        media.wire()
        media.transport.onConnected?()
        return channel != nil
    }
    func deliver(_ source: Channel) {
        guard let window, media.connected, !media.closed else { return }
        if window.send(.synthetic, from: source, number: replay ? 0 : next) { next += 1 }
    }
    var approval: Approval {
        switch MockService.shared.status {
        case .notRegistered: return .absent
        case .requiresApproval: return .pending
        case .enabled: return .enabled
        }
    }
    var corroborated: Surface?
    var evidence: Evidence?
    func snapshot() -> Evidence? {
        guard var item = evidence else { return nil }
        item.approved = approval.permits(localConsent: item.approved)
        item.identity = pair?.verify(owner: owner)
        guard let corroborated, corroborated == monitor.surface else { return nil }
        item.surface = corroborated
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
        if channel != nil { media.closed = true }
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
            guard connect() else { stop(); return "denied" }
        case "request":
            guard evidence?.approved == true, pair?.verify(owner: owner) != nil else { return "denied" }
            do { try Registration.setEnabled(true) } catch { return "denied" }
            return MockService.shared.prompted && approval == .pending ? "pending" : "denied"
        case "approved":
            if approval == .pending { MockService.shared.status = .enabled }
        case "pending":
            MockService.shared.status = .requiresApproval
            window?.revoke()
        case "unregistered", "removalFailed":
            evidence?.approved = false
            window?.revoke()
            MockService.shared.failRemoval = input["step"] == "removalFailed"
            do { try Registration.setEnabled(false) } catch { return "retryRemoval" }
        case "localApproval": evidence?.approved = true
        case "trustedProcess", "wrongRole", "oldBuild", "copy", "unsigned",
             "foreignHelper", "otherAudit", "noRuntime", "libraryException":
            pair = syntheticPair(input["step"] ?? "")
        case "control": evidence?.controlAllowed = true
        case "lock", "notificationOnly":
            monitor.change(.locked(owner))
            corroborated = input["step"] == "lock" ? monitor.surface : nil
        case "targetChanged": corroborated = .desktop
        case "wrongGeneration": corroborated = .locked(owner, 99)
        case "wrongConsole": corroborated = .locked(other, 1)
        case "arm":
            guard let channel, window == nil else { stop(); return "denied" }
            window = Window(channel: channel, helper: helper, inspect: { [weak self] in self?.snapshot() },
                            clock: { [weak self] in self?.now ?? 0 })
            monitor.active = window
            return window == nil ? "denied" : "armed"
        case "probe", "wrongChannel", "repeat", "picture", "unknownData":
            let prior = helper.count
            replay = input["step"] == "repeat"
            let source: PinnedMedia
            if input["step"] == "wrongChannel" {
                source = PinnedMedia()
                let other = Channel(owner: owner)
                source.controls.receive = { [weak self] in self?.deliver(other) }
                source.wire()
                source.transport.onConnected?()
            } else { source = media }
            let packet: Data
            switch input["step"] {
            case "picture": packet = Data("video-ready".utf8)
            case "unknownData": packet = Data()
            default: packet = Controls.sentinel
            }
            source.transport.onDataChannelMessage?(packet)
            replay = false
            return helper.count == prior + 1 ? "accepted" : "denied"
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
        case "untrusted": pair = nil; window?.revoke()
        case "readOnly": evidence?.controlAllowed = false; window?.revoke()
        case "mismatch": evidence?.publicationValid = false; window?.revoke()
        case "gap": evidence?.uninterrupted = false; window?.revoke()
        case "noEvidence": evidence = nil
        case "stale": now += 251
        case "expired": now += 15000; evidence?.observedAt = now
        case "rollback": now -= 1; evidence?.observedAt = now
        case "failed": helper.available = false
        case "revoke": window?.revoke()
        case "disconnect": media.transport.onDisconnected?(); if channel == nil { stop() }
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
