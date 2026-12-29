import AppKit
import Foundation

// OpenSSH uses Terminal for its host-key check and password prompt. Neither
// credential is passed through the website, process arguments or a saved file.
let script = Bundle.main.resourceURL!.appendingPathComponent("Open InkHub Installer.command")
let terminal = Process()
terminal.executableURL = URL(fileURLWithPath: "/usr/bin/open")
terminal.arguments = ["-a", "Terminal", script.path]
do {
    try terminal.run()
    terminal.waitUntilExit()
    if terminal.terminationStatus != 0 { throw CocoaError(.executableNotLoadable) }
} catch {
    let alert = NSAlert()
    alert.messageText = "Could not open InkHub Installer"
    alert.informativeText = "Open Terminal and try again. Your device has not been changed."
    alert.addButton(withTitle: "OK")
    alert.runModal()
    exit(1)
}
