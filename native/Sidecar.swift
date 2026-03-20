import AppKit
import Foundation
import WebKit

struct SidecarOptions {
    let url: URL
    let width: CGFloat
    let height: CGFloat
}

func parseOptions() -> SidecarOptions {
    let args = CommandLine.arguments
    var urlString = "http://127.0.0.1:8765/web/?mode=sidecar"
    var width: CGFloat = 420
    var height: CGFloat = 860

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
        index += 1
    }

    guard let url = URL(string: urlString) else {
        fputs("Invalid URL: \(urlString)\n", stderr)
        exit(2)
    }

    return SidecarOptions(url: url, width: width, height: height)
}

final class SidecarBridge: NSObject, WKScriptMessageHandler {
    weak var delegate: SidecarAppDelegate?

    func userContentController(_ userContentController: WKUserContentController, didReceive message: WKScriptMessage) {
        guard message.name == "sidecar" else { return }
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

final class SidecarAppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let options: SidecarOptions
    private var window: NSPanel?
    private var bridge: SidecarBridge?

    init(options: SidecarOptions) {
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

        let panel = NSPanel(
            contentRect: NSRect(origin: origin, size: NSSize(width: width, height: height)),
            styleMask: [.titled, .closable, .resizable, .utilityWindow],
            backing: .buffered,
            defer: false
        )
        panel.isFloatingPanel = true
        panel.level = .floating
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = []
        panel.title = "Terminal Math Sidecar"
        panel.titlebarAppearsTransparent = false
        panel.titleVisibility = .visible
        panel.toolbarStyle = .unifiedCompact
        panel.isMovableByWindowBackground = false
        panel.minSize = NSSize(width: 320, height: 280)
        panel.delegate = self
        panel.standardWindowButton(.miniaturizeButton)?.isHidden = true

        let contentController = WKUserContentController()
        let bridge = SidecarBridge()
        bridge.delegate = self
        contentController.add(bridge, name: "sidecar")

        let config = WKWebViewConfiguration()
        config.userContentController = contentController

        let webView = WKWebView(frame: panel.contentView?.bounds ?? .zero, configuration: config)
        webView.autoresizingMask = [.width, .height]
        webView.setValue(false, forKey: "drawsBackground")
        panel.contentView?.addSubview(webView)
        webView.load(URLRequest(url: options.url))

        panel.orderFrontRegardless()
        window = panel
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

    func windowWillClose(_ notification: Notification) {
        NSApp.terminate(nil)
    }
}

let options = parseOptions()
let application = NSApplication.shared
application.setActivationPolicy(.accessory)
let delegate = SidecarAppDelegate(options: options)
application.delegate = delegate
application.run()
