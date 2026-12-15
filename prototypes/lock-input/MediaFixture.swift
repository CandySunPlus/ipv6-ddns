import Foundation

// No network transport. PinnedMedia.wire() is extracted from MediaEngine.swift.
final class Transport {
    var onConnected: (() -> Void)?
    var onDisconnected: (() -> Void)?
    var onDataChannelMessage: ((Data) -> Void)?
}
final class Capture {
    func viewerHasPicture() {}
    func requestKeyframe() {}
}
final class Controls {
    // Only the fixed, non-key sentinel reaches the simulated helper.
    static let sentinel = Data([0x01, 0x00])
    var receive: (() -> Void)?
    func handle(_ data: Data) {
        guard data == Self.sentinel else { return }
        receive?()
    }
}

final class PinnedMedia {
    let transport = Transport()
    let capture = Capture()
    let controls = Controls()
    let captureStarted = true
    var connected = false
    var closed = false
    var didStart: (() -> Void)?
    var didFinish: (() -> Void)?
    func startCursorPolling() {}
}

// Stand-in for the system API, isolated from the real framework even on Mac.
final class MockService {
    enum Status { case notRegistered, requiresApproval, enabled }
    enum Failure: Error { case unavailable }
    static let shared = MockService()
    static func openSystemSettingsLoginItems() { shared.prompted = true }
    var status = Status.notRegistered
    var prompted = false
    var failRemoval = false
    func register() throws {
        guard status == .notRegistered else { throw Failure.unavailable }
        status = .requiresApproval
    }
    func unregister() throws {
        if failRemoval { throw Failure.unavailable }
        status = .notRegistered
    }
}
