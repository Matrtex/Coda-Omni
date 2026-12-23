// 使用当前登录面板所属窗口启动系统临时授权会话，关闭面板时作废回调。

import AuthenticationServices
import SwiftUI

@MainActor
final class PluginWebAuthSession: ObservableObject {
    #if os(iOS)
    weak var anchorView: UIView?
    #else
    weak var anchorView: NSView?
    #endif

    @Published private(set) var active = false
    private var session: ASWebAuthenticationSession?
    private var presentation: AuthPresentation?
    private var timeout: Task<Void, Never>?
    private var currentState: String?

    func start(address: String?, completion: @escaping (PluginAuthorizationRequest.Outcome) -> Void) {
        guard !active else { return }
        guard let window = anchorView?.window, let request = PluginAuthorizationRequest(address: address) else {
            completion(.invalid)
            return
        }
        let auth = ASWebAuthenticationSession(
            url: request.url,
            callbackURLScheme: PluginAuthorizationRequest.callbackScheme
        ) { [weak self] url, error in
            Task { @MainActor in
                guard let self, self.currentState == request.state else { return }
                self.reset()
                if let error {
                    let cancelled = (error as? ASWebAuthenticationSessionError)?.code == .canceledLogin
                    completion(cancelled ? .cancelled : .invalid)
                } else if let url {
                    completion(request.outcome(for: url))
                } else {
                    completion(.invalid)
                }
            }
        }
        presentation = AuthPresentation(window: window)
        auth.presentationContextProvider = presentation
        auth.prefersEphemeralWebBrowserSession = true
        session = auth
        currentState = request.state
        active = true
        guard auth.start() else {
            reset()
            completion(.invalid)
            return
        }
        timeout = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: UInt64(PluginAuthorizationRequest.lifetime * 1_000_000_000))
            guard !Task.isCancelled, let self, self.currentState == request.state else { return }
            self.cancel()
            completion(.expired)
        }
    }

    func cancel() {
        let pending = session
        reset()
        pending?.cancel()
    }

    private func reset() {
        currentState = nil
        session = nil
        presentation = nil
        timeout?.cancel()
        timeout = nil
        active = false
    }
}

private final class AuthPresentation: NSObject, ASWebAuthenticationPresentationContextProviding {
    private let window: ASPresentationAnchor

    init(window: ASPresentationAnchor) {
        self.window = window
        super.init()
    }

    func presentationAnchor(for session: ASWebAuthenticationSession) -> ASPresentationAnchor {
        window
    }
}

// 每个弹窗单独绑定所属场景，避免多窗口时把授权界面交给其他窗口。
#if os(iOS)
struct PluginAuthAnchor: UIViewRepresentable {
    let session: PluginWebAuthSession

    func makeUIView(context: Context) -> UIView {
        let view = UIView(frame: .zero)
        view.isUserInteractionEnabled = false
        session.anchorView = view
        return view
    }

    func updateUIView(_ uiView: UIView, context: Context) {}
}
#else
struct PluginAuthAnchor: NSViewRepresentable {
    let session: PluginWebAuthSession

    func makeNSView(context: Context) -> NSView {
        let view = NSView(frame: .zero)
        session.anchorView = view
        return view
    }

    func updateNSView(_ nsView: NSView, context: Context) {}
}
#endif
