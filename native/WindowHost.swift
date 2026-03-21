import AppKit
import Foundation
import WebKit

struct WindowOptions {
    let url: URL
    let width: CGFloat
    let height: CGFloat
    let title: String
    let floating: Bool
    let pidFile: String?
}

func parseOptions() -> WindowOptions {
    let args = CommandLine.arguments
    var urlString = "http://127.0.0.1:8765/web/?mode=sidecar"
    var width: CGFloat = 420
    var height: CGFloat = 860
    var title = "termath Sidecar"
    var floating = true
    var pidFile: String?

    var index = 1
    while index < args.count {
        let arg = args[index]
        if arg == "--url", index + 1 < args.count {
            urlString = args[index + 1]
            index += 2
            continue
        }
        if arg == "--width", index + 1 < args.count {
            width = CGFloat(Double(args[index + 1]) ?? Double(width))
            index += 2
            continue
        }
        if arg == "--height", index + 1 < args.count {
            height = CGFloat(Double(args[index + 1]) ?? Double(height))
            index += 2
            continue
        }
        if arg == "--title", index + 1 < args.count {
            title = args[index + 1]
            index += 2
            continue
        }
        if arg == "--floating", index + 1 < args.count {
            floating = args[index + 1] == "true"
            index += 2
            continue
        }
        if arg == "--pid-file", index + 1 < args.count {
            pidFile = args[index + 1]
            index += 2
            continue
        }
        index += 1
    }

    guard let url = URL(string: urlString) else {
        fputs("Invalid URL: \(urlString)\n", stderr)
        exit(2)
    }

    return WindowOptions(url: url, width: width, height: height, title: title, floating: floating, pidFile: pidFile)
}

final class WindowBridge: NSObject, WKScriptMessageHandler {
    weak var delegate: WindowAppDelegate?

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.name == "termathWindow" else { return }
        guard let body = message.body as? [String: Any] else { return }
        guard let type = body["type"] as? String else { return }

        switch type {
        case "setPinned":
            guard let pinned = body["pinned"] as? Bool else { return }
            delegate?.setPinned(pinned)
        case "copyText":
            guard let text = body["text"] as? String else { return }
            delegate?.copyText(text)
        default:
            break
        }
    }
}

final class WindowAppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let options: WindowOptions
    private var window: NSWindow?
    private var bridge: WindowBridge?

    init(options: WindowOptions) {
        self.options = options
    }

    func applicationDidFinishLaunching(_ notification: Notification) {
        let screenFrame = NSScreen.main?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let width = min(options.width, screenFrame.width - 48)
        let height = min(options.height, screenFrame.height - 48)
        let origin = NSPoint(
            x: screenFrame.maxX - width - 24,
            y: max(screenFrame.minY + 24, screenFrame.maxY - height - 24)
        )

        let styleMask: NSWindow.StyleMask = options.floating
            ? [.titled, .closable, .resizable, .utilityWindow]
            : [.titled, .closable, .resizable, .miniaturizable]

        let window: NSWindow = options.floating
            ? NSPanel(
                contentRect: NSRect(origin: origin, size: NSSize(width: width, height: height)),
                styleMask: styleMask,
                backing: .buffered,
                defer: false
            )
            : NSWindow(
                contentRect: NSRect(origin: origin, size: NSSize(width: width, height: height)),
                styleMask: styleMask,
                backing: .buffered,
                defer: false
            )

        window.level = options.floating ? .floating : .normal
        window.collectionBehavior = []
        window.title = options.title
        window.titlebarAppearsTransparent = false
        window.titleVisibility = .visible
        window.toolbarStyle = .unifiedCompact
        window.isMovableByWindowBackground = false
        window.minSize = NSSize(width: 320, height: 280)
        window.delegate = self

        if let panel = window as? NSPanel {
            panel.isFloatingPanel = true
            panel.hidesOnDeactivate = false
            panel.standardWindowButton(.miniaturizeButton)?.isHidden = true
        }

        let contentController = WKUserContentController()
        let bridge = WindowBridge()
        bridge.delegate = self
        contentController.add(bridge, name: "termathWindow")

        let config = WKWebViewConfiguration()
        config.userContentController = contentController

        let webView = WKWebView(frame: window.contentView?.bounds ?? .zero, configuration: config)
        webView.autoresizingMask = [.width, .height]
        webView.setValue(false, forKey: "drawsBackground")
        window.contentView?.addSubview(webView)
        webView.load(URLRequest(url: options.url))

        if options.floating {
            window.setFrameOrigin(origin)
        } else {
            window.center()
        }
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        self.window = window
        self.bridge = bridge
    }

    func setPinned(_ pinned: Bool) {
        guard let window else { return }
        window.level = pinned ? .floating : .normal
    }

    func copyText(_ text: String) {
        let pasteboard = NSPasteboard.general
        pasteboard.clearContents()
        pasteboard.setString(text, forType: .string)
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool {
        true
    }

    func applicationWillTerminate(_ notification: Notification) {
        removePidFile()
    }

    func windowWillClose(_ notification: Notification) {
        removePidFile()
        NSApp.terminate(nil)
    }

    private func removePidFile() {
        guard let pidFile = options.pidFile, !pidFile.isEmpty else { return }
        try? FileManager.default.removeItem(atPath: pidFile)
    }
}

let options = parseOptions()
let application = NSApplication.shared
application.setActivationPolicy(.accessory)
let delegate = WindowAppDelegate(options: options)
application.delegate = delegate
application.run()
