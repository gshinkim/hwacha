// Hwacha: native AppKit + WKWebView shell around server/launcher.py.
// Build: scripts/package-mac.sh (swiftc, no Xcode project).
import AppKit
import WebKit

let uiPort: UInt16 = 47138, enginePort: UInt16 = 47137
let uiURL = URL(string: "http://127.0.0.1:\(uiPort)/hwacha/")!
let logURL = FileManager.default.homeDirectoryForCurrentUser
    .appendingPathComponent("Library/Logs/IridiumNitro.log")

func portOpen(_ port: UInt16) -> Bool {
    let fd = socket(AF_INET, SOCK_STREAM, 0)
    guard fd >= 0 else { return false }
    defer { close(fd) }
    var addr = sockaddr_in()
    addr.sin_family = sa_family_t(AF_INET)
    addr.sin_port = port.bigEndian
    addr.sin_addr.s_addr = inet_addr("127.0.0.1")
    return withUnsafePointer(to: &addr) {
        $0.withMemoryRebound(to: sockaddr.self, capacity: 1) {
            connect(fd, $0, socklen_t(MemoryLayout<sockaddr_in>.size)) == 0
        }
    }
}

func htmlEscape(_ s: String) -> String {
    s.replacingOccurrences(of: "&", with: "&amp;").replacingOccurrences(of: "<", with: "&lt;")
}

/// Longest a quit waits for the page to save. A save is one IndexedDB transaction (tens of ms even with calibration
/// runs); this only bounds a hung or crashed page, and matches the engine-shutdown wait in applicationWillTerminate.
let flushTimeout: TimeInterval = 2

final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate, WKUIDelegate, WKNavigationDelegate,
                         WKDownloadDelegate {
    var window: NSWindow!
    var web: WKWebView!
    var server: Process?
    var startedAt = Date()
    var flushing = false, flushed = false
    var bridgeActivity: NSObjectProtocol?

    func applicationDidFinishLaunching(_ n: Notification) {
        buildMenu()
        let cfg = WKWebViewConfiguration()
        if #unavailable(macOS 13.3) {
            // Preserve the inspector on early macOS 13 when the legacy WebKit setter is available.
            if cfg.preferences.responds(to: NSSelectorFromString("_setDeveloperExtrasEnabled:")) {
                cfg.preferences.setValue(true, forKey: "developerExtrasEnabled")
            }
        }
        if #available(macOS 14.0, *) {
            // Allow inactive WebContent to run. WebKit still manages hidden-page timers and rendering.
            cfg.preferences.inactiveSchedulingPolicy = .none
        } else {
            // Best-effort WebKit SPI for macOS 13, which has no public inactiveSchedulingPolicy.
            let setter = NSSelectorFromString("_setPageVisibilityBasedProcessSuppressionEnabled:")
            let preferences = cfg.preferences
            if preferences.responds(to: setter), let implementation = preferences.method(for: setter) {
                typealias Setter = @convention(c) (AnyObject, Selector, ObjCBool) -> Void
                unsafeBitCast(implementation, to: Setter.self)(preferences, setter, false)
            }
        }
        bridgeActivity = ProcessInfo.processInfo.beginActivity(options: .userInitiatedAllowingIdleSystemSleep,
                                                               reason: "Serve Hwacha MCP app requests")
        web = WKWebView(frame: .zero, configuration: cfg)
        web.uiDelegate = self
        web.navigationDelegate = self
        if #available(macOS 13.3, *) { web.isInspectable = true }
        window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 1400, height: 900),
                          styleMask: [.titled, .closable, .miniaturizable, .resizable],
                          backing: .buffered, defer: false)
        window.title = "Hwacha"
        window.delegate = self
        window.contentView = web
        window.center()
        window.setFrameAutosaveName("IridiumNitroMain")
        window.makeKeyAndOrderFront(nil)
        showStatus("Starting Nitro engine…")
        startServer()
        NSApp.activate(ignoringOtherApps: true)
    }

    func showStatus(_ msg: String, detail: String = "") {
        web.loadHTMLString("""
        <html><body style="font:13px -apple-system;color:#888;background:Canvas;display:flex;
        align-items:center;justify-content:center;height:90vh;flex-direction:column">
        <div>\(htmlEscape(msg))</div><pre style="max-width:90vw;white-space:pre-wrap">\(htmlEscape(detail))</pre>
        </body></html>
        """, baseURL: nil)
    }

    // MARK: engine process
    func startServer() {
        if portOpen(uiPort) && portOpen(enginePort) {  // already running (e.g. scripts/dev.sh or another copy)
            web.load(URLRequest(url: uiURL)); return
        }
        let res = Bundle.main.resourceURL!
        let bundledPython = res.appendingPathComponent("python/bin/python3").path
        let developmentPython = FileManager.default.homeDirectoryForCurrentUser
            .appendingPathComponent("Library/Application Support/Hwacha/python/bin/python3").path
        let python = FileManager.default.fileExists(atPath: bundledPython) ? bundledPython : developmentPython
        guard FileManager.default.isExecutableFile(atPath: python) else {
            showStatus("Hwacha's engine is not installed", detail: "Run scripts/setup-engine.sh in the Hwacha folder, then reopen Hwacha."); return
        }
        let p = Process()
        p.executableURL = URL(fileURLWithPath: python)
        p.arguments = ["-EsBu", "-X", "utf8", res.appendingPathComponent("server/launcher.py").path,
                       "--dist", res.appendingPathComponent("dist").path, "--watch-parent"]
        try? FileManager.default.createDirectory(at: logURL.deletingLastPathComponent(),
                                                 withIntermediateDirectories: true)
        FileManager.default.createFile(atPath: logURL.path, contents: nil)
        if let log = try? FileHandle(forWritingTo: logURL) { p.standardOutput = log; p.standardError = log }
        p.terminationHandler = { [weak self] proc in
            DispatchQueue.main.async { self?.serverDied(proc.terminationStatus) }
        }
        do { try p.run() } catch { showStatus("Could not start engine", detail: "\(error)"); return }
        server = p
        startedAt = Date()
        waitForPorts()
    }

    func waitForPorts() {
        guard let p = server, p.isRunning else { return }
        if portOpen(uiPort) && portOpen(enginePort) { web.load(URLRequest(url: uiURL)); return }
        if Date().timeIntervalSince(startedAt) > 60 {
            showStatus("Engine did not start within 60 s", detail: "See \(logURL.path)"); return
        }
        DispatchQueue.main.asyncAfter(deadline: .now() + 0.15) { self.waitForPorts() }
    }

    func serverDied(_ status: Int32) {
        guard server != nil else { return }  // quitting
        server = nil
        let tail = (try? String(contentsOf: logURL, encoding: .utf8)).map { String($0.suffix(4000)) } ?? ""
        showStatus("Nitro engine exited (status \(status)). Restart the app.", detail: tail)
    }

    func applicationWillTerminate(_ n: Notification) {
        defer {
            if let bridgeActivity { ProcessInfo.processInfo.endActivity(bridgeActivity) }
        }
        guard let p = server else { return }
        server = nil
        p.terminate()
        let deadline = Date().addingTimeInterval(2)
        while p.isRunning && Date() < deadline { usleep(50_000) }
        if p.isRunning { kill(p.processIdentifier, SIGKILL) }
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ s: NSApplication) -> Bool { true }

    // MARK: save before quitting
    // The web view is torn down without pagehide/beforeunload on quit, so autosaves still inside their 1 s debounce
    // would be lost. Every exit (Cmd-Q, Quit menu, logout, red button, Cmd-W) comes through applicationShouldTerminate:
    // ask the page to write everything (window.hwachaFlush, hwacha/src/app/useAutoSave.ts), wait for it, then quit.
    func windowShouldClose(_ w: NSWindow) -> Bool {
        NSApp.terminate(nil)  // closing the only window quits anyway; this way the page saves first
        return false
    }

    func applicationShouldTerminate(_ s: NSApplication) -> NSApplication.TerminateReply {
        if flushed { return .terminateNow }
        if flushing { return .terminateCancel }  // a second Cmd-Q while saving; the first one still quits
        flushing = true
        var replied = false
        let finish = { [weak self] in
            guard !replied else { return }
            replied = true
            self?.flushed = true
            NSApp.reply(toApplicationShouldTerminate: true)
        }
        // No page, a status page, or no project open: hwachaFlush is missing or resolves at once. An error means the
        // page is gone, so there is nothing left to save. Either way, quit.
        web.callAsyncJavaScript("await window.hwachaFlush?.(); return true", arguments: [:], in: nil,
                                in: .page) { _ in finish() }
        DispatchQueue.main.asyncAfter(deadline: .now() + flushTimeout) { finish() }
        return .terminateLater
    }

    // MARK: menus (Edit menu makes copy/paste work inside WKWebView)
    func buildMenu() {
        let main = NSMenu()
        func sub(_ title: String, _ items: [NSMenuItem]) {
            let item = NSMenuItem(); let m = NSMenu(title: title)
            items.forEach(m.addItem); item.submenu = m; main.addItem(item)
        }
        func it(_ t: String, _ a: Selector?, _ k: String, _ mods: NSEvent.ModifierFlags = .command) -> NSMenuItem {
            let i = NSMenuItem(title: t, action: a, keyEquivalent: k); i.keyEquivalentModifierMask = mods; return i
        }
        sub("Hwacha", [
            it("About Hwacha", #selector(NSApplication.orderFrontStandardAboutPanel(_:)), ""),
            .separator(),
            it("Hide Hwacha", #selector(NSApplication.hide(_:)), "h"),
            it("Hide Others", #selector(NSApplication.hideOtherApplications(_:)), "h", [.command, .option]),
            it("Show All", #selector(NSApplication.unhideAllApplications(_:)), ""),
            .separator(),
            it("Quit Hwacha", #selector(NSApplication.terminate(_:)), "q"),
        ])
        sub("Edit", [
            it("Undo", Selector(("undo:")), "z"),
            it("Redo", Selector(("redo:")), "z", [.command, .shift]),
            .separator(),
            it("Cut", #selector(NSText.cut(_:)), "x"),
            it("Copy", #selector(NSText.copy(_:)), "c"),
            it("Paste", #selector(NSText.paste(_:)), "v"),
            it("Select All", #selector(NSText.selectAll(_:)), "a"),
        ])
        sub("View", [
            it("Reload", #selector(reloadPage), "r"),
            it("Actual Size", #selector(zoomReset), "0"),
            it("Zoom In", #selector(zoomIn), "="),
            it("Zoom Out", #selector(zoomOut), "-"),
            .separator(),
            it("Enter Full Screen", #selector(NSWindow.toggleFullScreen(_:)), "f", [.command, .control]),
        ])
        sub("Window", [
            it("Minimize", #selector(NSWindow.performMiniaturize(_:)), "m"),
            it("Zoom", #selector(NSWindow.performZoom(_:)), ""),
            it("Close", #selector(NSWindow.performClose(_:)), "w"),
        ])
        NSApp.mainMenu = main
    }
    @objc func reloadPage() { web.reload() }
    @objc func zoomReset() { web.pageZoom = 1 }
    @objc func zoomIn() { web.pageZoom = min(web.pageZoom + 0.1, 3) }
    @objc func zoomOut() { web.pageZoom = max(web.pageZoom - 0.1, 0.5) }

    // MARK: file uploads, JS dialogs, new windows
    func webView(_ w: WKWebView, runOpenPanelWith params: WKOpenPanelParameters, initiatedByFrame f: WKFrameInfo,
                 completionHandler done: @escaping ([URL]?) -> Void) {
        let panel = NSOpenPanel()
        panel.allowsMultipleSelection = params.allowsMultipleSelection
        panel.canChooseDirectories = params.allowsDirectories
        panel.canChooseFiles = true
        panel.beginSheetModal(for: window) { done($0 == .OK ? panel.urls : nil) }
    }

    func webView(_ w: WKWebView, runJavaScriptAlertPanelWithMessage m: String, initiatedByFrame f: WKFrameInfo,
                 completionHandler done: @escaping () -> Void) {
        let a = NSAlert(); a.messageText = m
        a.beginSheetModal(for: window) { _ in done() }
    }

    func webView(_ w: WKWebView, runJavaScriptConfirmPanelWithMessage m: String, initiatedByFrame f: WKFrameInfo,
                 completionHandler done: @escaping (Bool) -> Void) {
        let a = NSAlert(); a.messageText = m
        a.addButton(withTitle: "OK"); a.addButton(withTitle: "Cancel")
        a.beginSheetModal(for: window) { done($0 == .alertFirstButtonReturn) }
    }

    func webView(_ w: WKWebView, runJavaScriptTextInputPanelWithPrompt p: String, defaultText d: String?,
                 initiatedByFrame f: WKFrameInfo, completionHandler done: @escaping (String?) -> Void) {
        let a = NSAlert(); a.messageText = p
        let field = NSTextField(frame: NSRect(x: 0, y: 0, width: 300, height: 24)); field.stringValue = d ?? ""
        a.accessoryView = field
        a.addButton(withTitle: "OK"); a.addButton(withTitle: "Cancel")
        a.beginSheetModal(for: window) { done($0 == .alertFirstButtonReturn ? field.stringValue : nil) }
    }

    // target=_blank / window.open: external links go to the default browser
    func webView(_ w: WKWebView, createWebViewWith c: WKWebViewConfiguration, for action: WKNavigationAction,
                 windowFeatures f: WKWindowFeatures) -> WKWebView? {
        if let u = action.request.url, u.scheme != "blob" { NSWorkspace.shared.open(u) }
        return nil
    }

    // MARK: downloads -> ~/Downloads
    func webView(_ w: WKWebView, decidePolicyFor action: WKNavigationAction,
                 decisionHandler done: @escaping (WKNavigationActionPolicy) -> Void) {
        if action.shouldPerformDownload { done(.download); return }
        if let u = action.request.url, action.targetFrame?.isMainFrame == true, let h = u.host,
           h != "127.0.0.1", u.scheme == "http" || u.scheme == "https" {
            NSWorkspace.shared.open(u); done(.cancel); return  // keep the app window on the app
        }
        done(.allow)
    }

    func webView(_ w: WKWebView, decidePolicyFor response: WKNavigationResponse,
                 decisionHandler done: @escaping (WKNavigationResponsePolicy) -> Void) {
        done(response.canShowMIMEType ? .allow : .download)
    }

    func webView(_ w: WKWebView, navigationAction a: WKNavigationAction, didBecome d: WKDownload) { d.delegate = self }
    func webView(_ w: WKWebView, navigationResponse r: WKNavigationResponse, didBecome d: WKDownload) { d.delegate = self }

    func download(_ d: WKDownload, decideDestinationUsing r: URLResponse, suggestedFilename name: String,
                  completionHandler done: @escaping (URL?) -> Void) {
        let dir = FileManager.default.urls(for: .downloadsDirectory, in: .userDomainMask)[0]
        let base = (name as NSString).deletingPathExtension, ext = (name as NSString).pathExtension
        var url = dir.appendingPathComponent(name), n = 1
        while FileManager.default.fileExists(atPath: url.path) {
            url = dir.appendingPathComponent(ext.isEmpty ? "\(base) \(n)" : "\(base) \(n).\(ext)"); n += 1
        }
        done(url)
    }

    func download(_ d: WKDownload, didFailWithError e: Error, resumeData: Data?) {
        let a = NSAlert(); a.messageText = "Download failed"; a.informativeText = e.localizedDescription
        a.beginSheetModal(for: window)
    }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.setActivationPolicy(.regular)
app.run()
