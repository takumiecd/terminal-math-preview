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

final class SidecarAppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private let options: SidecarOptions
    private var window: NSPanel?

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
            styleMask: [.titled, .closable, .resizable, .fullSizeContentView, .utilityWindow, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        panel.isFloatingPanel = true
        panel.level = .floating
        panel.hidesOnDeactivate = false
        panel.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary]
        panel.title = "Terminal Math Sidecar"
        panel.titlebarAppearsTransparent = true
        panel.titleVisibility = .hidden
        panel.isMovableByWindowBackground = true
        panel.delegate = self
        panel.standardWindowButton(.miniaturizeButton)?.isHidden = true
        panel.standardWindowButton(.zoomButton)?.isHidden = true

        let webView = WKWebView(frame: panel.contentView?.bounds ?? .zero)
        webView.autoresizingMask = [.width, .height]
        webView.setValue(false, forKey: "drawsBackground")
        panel.contentView?.addSubview(webView)
        webView.load(URLRequest(url: options.url))

        panel.orderFrontRegardless()
        window = panel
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
