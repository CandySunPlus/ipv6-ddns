// Run separately with swift. No hooks, input, sessions, prompts or service changes.
// A negative signal can block. A positive signal never authorizes lock input.
#if os(macOS)
import CoreFoundation
import Darwin
import SystemConfiguration

guard getuid() != 0, getuid() == geteuid() else { exit(2) }
func consoleMatches() -> Bool? {
    var uid: uid_t = 0
    guard SCDynamicStoreCopyConsoleUser(nil, &uid, nil) != nil else { return nil }
    return uid != 0 && uid == getuid()
}
var same = 0
var different = 0
var unknown = 0
for _ in 0..<30 {
    switch consoleMatches() {
    case .some(true): same += 1
    case .some(false): different += 1
    case .none: unknown += 1
    }
    sleep(1)
}
print("same=\(same) different=\(different) unavailable=\(unknown) lock_evidence=none")
#else
print("macOS only. No console observation performed.")
#endif
