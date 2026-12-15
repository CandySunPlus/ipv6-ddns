import Foundation
#if os(macOS)
import Security
#endif

// Inputs must come from a reviewed manifest and the kernel, never the sender.
// There is deliberately no shipped team, release hash or authorization fallback.
enum Role: String {
    case host = "com.reddawn.tailremote"
    case helper = "com.ipv6ddns.lock-input"
}

struct Pin {
    let role: Role
    let team: String
    let cdhash: String

    var requirement: String? {
        guard team.utf8.count == 10, team.allSatisfy({ $0.isASCII && ($0.isUppercase || $0.isNumber) }),
              cdhash.utf8.count == 40, cdhash.allSatisfy({ $0.isASCII && $0.isHexDigit })
        else { return nil }
        return "anchor apple generic and identifier \"\(role.rawValue)\" " +
            "and certificate 1[field.1.2.840.113635.100.6.2.6] exists " +
            "and certificate leaf[field.1.2.840.113635.100.6.1.13] exists " +
            "and certificate leaf[subject.OU] = \"\(team)\" and cdhash H\"\(cdhash)\""
    }

    #if os(macOS)
    // Read-only. The caller must take the token from authenticated IPC, never
    // deserialize it from the wire or substitute a PID. No listener in this build.
    func matchesKernelPeer(_ token: audit_token_t) -> Bool {
        guard let source = requirement else { return false }
        var req: SecRequirement?
        guard SecRequirementCreateWithString(source as CFString, [], &req) == errSecSuccess,
              let req else { return false }
        var peer: SecCode?
        let bytes = withUnsafeBytes(of: token) { Data($0) }
        let attrs = [kSecGuestAttributeAudit: bytes] as CFDictionary
        guard SecCodeCopyGuestWithAttributes(nil, attrs, [], &peer) == errSecSuccess,
              let peer else { return false }
        return SecCodeCheckValidity(peer, [], req) == errSecSuccess
    }
    #endif
}

// Immutable observations for the two ends of a single authenticated IPC link.
// The release checker must separately validate canonical paths, full nested
// signatures and runtime entitlements before allowing a pin into the manifest.
struct Peer {
    let process: UUID
    let pin: Pin
    var signatureValid: Bool
    var canonicalInstall: Bool
    var hardened: Bool
    var libraryException: Bool
    var console: Console?

    func matches(_ expected: Pin) -> Bool {
        signatureValid && canonicalInstall && hardened && !libraryException &&
        expected.requirement != nil && pin.requirement == expected.requirement
    }
}

struct Pair {
    let host: Peer
    let helper: Peer
    let expectedHost: Pin
    let expectedHelper: Pin

    func verify(owner: Console) -> Identity? {
        guard expectedHost.role == .host, expectedHelper.role == .helper,
              expectedHost.team == expectedHelper.team,
              host.matches(expectedHost), helper.matches(expectedHelper),
              host.process != helper.process, host.console == owner, helper.console == nil
        else { return nil }
        return Identity(host: host.process, helper: helper.process)
    }
}

struct Identity: Equatable {
    let host: UUID
    let helper: UUID
}
