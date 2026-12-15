// Offline model. No key payload, framework registration, IPC or event posting.
import Foundation

struct Console: Equatable {
    let uid: UInt32
    let auditSession: UInt32
    let graphicalSession: UInt32
}

enum Surface: Equatable {
    case unknown, desktop, secureField, loggedOut
    case locked(Console, UInt64) // unique lock generation, never a password field
}

struct Evidence {
    var foreground: Console?
    var surface: Surface
    var uninterrupted = true
    var approved = false
    var identity: Identity?
    var controlAllowed = false
    var transportLive = false
    var publicationValid = false
    var observedAt: UInt64
}

// Reference identity, never a name, IP address, cookie or caller-supplied ID.
// This object represents a single verified offer AND its exact data channel.
final class Channel {
    let owner: Console
    private(set) var closed = false
    private var used = false
    init(owner: Console) { self.owner = owner }
    func claim() -> Bool {
        guard !closed, !used else { return false }
        used = true
        return true
    }
    func disconnect() { closed = true }
}

enum Probe { case synthetic }
protocol MockHelper: AnyObject {
    func accept(_ event: Probe) -> Bool
}

// Single serial executor. Continuous monotonic milliseconds, including sleep.
// Create only from the trusted local approval path. Never let remote data
// supply Evidence. A failed check burns the grant instead of pausing it.
final class Window {
    private weak var bound: Channel?
    private let helper: MockHelper
    private let identity: Identity
    private let surface: Surface
    private var last: UInt64
    private let started: UInt64
    private var sequence: UInt64 = 0
    private let inspect: () -> Evidence?
    private let clock: () -> UInt64

    init?(channel: Channel, helper: MockHelper, inspect: @escaping () -> Evidence?,
          clock: @escaping () -> UInt64) {
        guard channel.claim(), let initial = inspect(),
              let peers = initial.identity,
              case .locked(let owner, let generation) = initial.surface,
              owner == channel.owner, owner.uid != 0, owner.auditSession != 0,
              owner.graphicalSession != 0, generation != 0 else { return nil }
        identity = peers
        bound = channel
        surface = initial.surface
        self.helper = helper
        self.inspect = inspect
        self.clock = clock
        started = clock()
        last = started
        guard valid(channel, initial, started) else { return nil }
    }

    private func valid(_ channel: Channel, _ e: Evidence, _ now: UInt64) -> Bool {
        bound === channel && !channel.closed && e.approved && e.identity == identity &&
        e.controlAllowed && e.transportLive && e.publicationValid && e.uninterrupted &&
        e.foreground == channel.owner && e.surface == surface &&
        now >= last && now - started < 15_000 &&
        now >= e.observedAt && now - e.observedAt <= 250
    }

    func revoke() { bound = nil }

    // Disconnect, console switch, evidence gap, unlock and local cancellation
    // must call revoke directly, even when no probe is pending.
    func send(_ probe: Probe, from channel: Channel, number: UInt64) -> Bool {
        guard let e = inspect() else { revoke(); return false }
        let now = clock()
        guard valid(channel, e, now), number == sequence, sequence < 128 else {
            revoke()
            return false
        }
        last = now
        sequence += 1
        guard helper.accept(probe) else { revoke(); return false }
        return true
    }
}

// Consume only trusted local observations. A report of a secure field does not
// create a lock. An uninterrupted, fresh snapshot is separately required.
final class ConsoleMonitor {
    enum Change {
        case locked(Console)
        case foreground(Console?)
        case unlock, missingEvents, secureField
    }

    private var generation: UInt64 = 0
    private(set) var surface: Surface = .unknown
    private(set) var foreground: Console?
    weak var active: Window?

    func change(_ event: Change) {
        active?.revoke()
        active = nil
        surface = .unknown
        switch event {
        case .locked(let console):
            guard foreground == console, generation < UInt64.max else { return }
            generation += 1
            surface = .locked(console, generation)
        case .foreground(let user):
            foreground = user
            surface = user == nil ? .loggedOut : .desktop
        case .unlock: surface = .desktop
        case .missingEvents: foreground = nil
        case .secureField: surface = .secureField
        }
    }
}
