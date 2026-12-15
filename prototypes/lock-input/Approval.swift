// A read-only translation of the upstream SMAppService status contract.
// No registration, launch, socket, or privileged executable in this target.
#if os(macOS)
import ServiceManagement
#endif

enum Approval {
    case absent, pending, enabled, unknown

    #if os(macOS)
    @available(macOS 13.0, *)
    static func from(_ status: SMAppService.Status) -> Approval {
        switch status {
        case .enabled: return .enabled
        case .requiresApproval: return .pending
        case .notRegistered, .notFound: return .absent
        @unknown default: return .unknown
        }
    }
    #endif

    // System registration never replaces the separate local consent.
    func permits(localConsent: Bool) -> Bool { self == .enabled && localConsent }
}
