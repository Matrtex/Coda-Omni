// Apple 全端原生平台账号登录弹窗：支持多渠道扫码自动轮询、手机验证码与 Cookie 凭据导入（零 WKWebView）。

import SwiftUI
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

struct PlatformAuthSheetView: View {
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.dismiss) private var dismiss
    @Environment(\.openURL) private var openURL
    let bridge: BridgeClient
    let platform: PlatformAccountSummary
    let onLoggedIn: (String) -> Void

    @State private var mode: String
    @State private var selectedChannel: String
    @State private var qrKey = ""
    @State private var qrBase64: String?
    @State private var qrStatus = "正在生成二维码…"
    @State private var qrExpired = false
    @State private var countryCode = "86"
    @State private var phone = ""
    @State private var smsCode = ""
    @State private var cookieText = ""
    @State private var errorMsg = ""
    @State private var pollTask: Task<Void, Never>?

    private var spec: CodaLiquidGlassSpec {
        CodaLiquidGlassSpec.resolved(for: colorScheme)
    }

    init(bridge: BridgeClient, platform: PlatformAccountSummary, onLoggedIn: @escaping (String) -> Void) {
        self.bridge = bridge
        self.platform = platform
        self.onLoggedIn = onLoggedIn
        let initMode = platform.supportsWebLogin ? "web" : (platform.supportsQr ? "qr" : (platform.supportsSms ? "sms" : "cookie"))
        _mode = State(initialValue: initMode)
        _selectedChannel = State(initialValue: platform.qrChannels.first?.id ?? "")
    }

    var body: some View {
        NavigationView {
            ScrollView {
                VStack(spacing: 18) {
                    Text("凭据仅保存在本地 Bridge 沙盒中，登录后即可同步歌单并解锁无损音源。")
                        .font(.caption)
                        .foregroundColor(.secondary)
                        .multilineTextAlignment(.center)

                    Picker("登录方式", selection: $mode) {
                        if platform.supportsWebLogin {
                            Text(platform.sourceId == "itunes" ? "Apple 官方登录" : "官方页面登录").tag("web")
                        }
                        if platform.supportsQr { Text("扫码登录").tag("qr") }
                        if platform.supportsSms { Text("短信验证码").tag("sms") }
                        if !platform.supportsWebLogin && (platform.supportsCookie || (!platform.supportsQr && !platform.supportsSms)) {
                            Text("Cookie 凭据").tag("cookie")
                        }
                    }
                    .pickerStyle(.segmented)
                    .onChange(of: mode) { next in
                        errorMsg = ""
                        if next == "qr" { startQrFlow() } else { stopPolling() }
                    }

                    if mode == "web" {
                        webLoginSection
                    } else if mode == "qr" {
                        qrSection
                    } else if mode == "sms" {
                        smsSection
                    } else {
                        cookieSection
                    }

                    if !errorMsg.isEmpty {
                        Text(errorMsg)
                            .font(.caption)
                            .foregroundColor(.red)
                            .multilineTextAlignment(.center)
                    }
                }
                .padding(20)
            }
            .navigationTitle("登录 \(platform.name)")
            .toolbar {
                ToolbarItem(placement: .cancellationAction) {
                    Button("关闭") {
                        stopPolling()
                        dismiss()
                    }
                }
            }
        }
        .onAppear {
            if mode == "qr" { startQrFlow() }
        }
        .onDisappear {
            stopPolling()
        }
        #if os(macOS)
        .frame(minWidth: 420, minHeight: 500)
        #endif
    }

    private var webLoginSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("1. 通过系统浏览器打开 Apple Music 官方页面登录您的 Apple ID，完成后粘贴 media-user-token 以同步 iCloud 资料库。")
                .font(.caption)
                .foregroundColor(.secondary)
            Button(action: {
                let raw = platform.webLoginUrl ?? "https://music.apple.com/cn/login"
                if let url = URL(string: raw) { openURL(url) }
            }) {
                Text("打开 Apple Music 官方登录页")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.accentForegroundInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 10)
                    .background(spec.accentColor, in: Capsule())
            }
            .buttonStyle(LiquidGlassButtonStyle())
            Text("2. 粘贴 media-user-token 或完整 Cookie 凭据：")
                .font(.caption)
                .foregroundColor(.secondary)
            TextEditor(text: $cookieText)
                .frame(height: 96)
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.secondary.opacity(0.25), lineWidth: 1))
            Button(action: {
                Task {
                    if let nick = await bridge.cookieLogin(sourceId: platform.sourceId, cookie: cookieText) {
                        onLoggedIn(nick)
                        dismiss()
                    } else {
                        errorMsg = "Apple Music 令牌无效或已过期，请重新登录获取 media-user-token"
                    }
                }
            }) {
                Text("验证并同步 Apple 资料库")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.accentForegroundInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 10)
                    .background(spec.accentColor, in: Capsule())
            }
            .buttonStyle(LiquidGlassButtonStyle())
        }
    }

    private var qrSection: some View {
        VStack(spacing: 14) {
            if platform.qrChannels.count > 1 {
                Picker("扫码渠道", selection: $selectedChannel) {
                    ForEach(platform.qrChannels) { ch in
                        Text(ch.label).tag(ch.id)
                    }
                }
                .pickerStyle(.segmented)
                .onChange(of: selectedChannel) { _ in startQrFlow() }
            }

            ZStack {
                RoundedRectangle(cornerRadius: 18, style: .continuous)
                    .fill(Color.white)
                    .frame(width: 210, height: 210)
                    .shadow(color: .black.opacity(0.16), radius: 14, y: 6)

                if let b64 = qrBase64, let img = decodePlatformImage(base64: b64) {
                    img
                        .interpolation(.none)
                        .resizable()
                        .scaledToFit()
                        .frame(width: 186, height: 186)
                } else {
                    ProgressView()
                }
            }

            Text(qrStatus)
                .font(.footnote)
                .foregroundColor(.secondary)
                .multilineTextAlignment(.center)

            Button(qrExpired ? "二维码已过期，重新生成" : "刷新二维码") {
                startQrFlow()
            }
            .buttonStyle(.bordered)
        }
    }

    private var smsSection: some View {
        VStack(spacing: 12) {
            HStack(spacing: 8) {
                TextField("86", text: $countryCode)
                    .frame(width: 56)
                    .textFieldStyle(.roundedBorder)
                TextField("输入手机号", text: $phone)
                    .textFieldStyle(.roundedBorder)
            }
            HStack(spacing: 8) {
                TextField("短信验证码", text: $smsCode)
                    .textFieldStyle(.roundedBorder)
                Button("发送验证码") {
                    Task {
                        let ok = await bridge.sendSmsCode(sourceId: platform.sourceId, phone: phone, countryCode: countryCode)
                        errorMsg = ok ? "验证码已发送，请注意查收" : "发送验证码失败"
                    }
                }
                .buttonStyle(.bordered)
                .disabled(phone.trimmingCharacters(in: .whitespaces).isEmpty)
            }
            Button(action: {
                Task {
                    if let nick = await bridge.smsLogin(sourceId: platform.sourceId, phone: phone, code: smsCode, countryCode: countryCode) {
                        onLoggedIn(nick)
                        dismiss()
                    } else {
                        errorMsg = "短信验证登录失败"
                    }
                }
            }) {
                Text("验证并登录")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.accentForegroundInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 10)
                    .background(spec.accentColor, in: Capsule())
            }
            .buttonStyle(LiquidGlassButtonStyle())
        }
    }

    private var cookieSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("粘贴该平台的 Cookie 字符串：")
                .font(.caption)
                .foregroundColor(.secondary)
            TextEditor(text: $cookieText)
                .frame(height: 110)
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.secondary.opacity(0.25), lineWidth: 1))
            Button(action: {
                Task {
                    if let nick = await bridge.cookieLogin(sourceId: platform.sourceId, cookie: cookieText) {
                        onLoggedIn(nick)
                        dismiss()
                    } else {
                        errorMsg = "凭据校验失败，请检查 Cookie 内容"
                    }
                }
            }) {
                Text("保存凭据并登录")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.accentForegroundInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 10)
                    .background(spec.accentColor, in: Capsule())
            }
            .buttonStyle(LiquidGlassButtonStyle())
        }
    }

    private func stopPolling() {
        pollTask?.cancel()
        pollTask = nil
        let keyToCancel = qrKey
        qrKey = ""
        if !keyToCancel.isEmpty {
            Task { await bridge.cancelQrLogin(sourceId: platform.sourceId, key: keyToCancel) }
        }
    }

    private func startQrFlow() {
        stopPolling()
        qrExpired = false
        errorMsg = ""
        qrStatus = "正在生成二维码…"
        pollTask = Task {
            guard let res = await bridge.createQrLogin(sourceId: platform.sourceId, channel: selectedChannel) else {
                await MainActor.run {
                    qrStatus = "生成二维码失败"
                    errorMsg = "请确认插件支持扫码登录且 Bridge 在线"
                }
                return
            }
            await MainActor.run {
                qrKey = res.key
                qrBase64 = res.imageBase64
                qrStatus = res.prompt ?? "请使用手机客户端扫码确认登录"
            }
            while !Task.isCancelled && !res.key.isEmpty {
                try? await Task.sleep(nanoseconds: 1_500_000_000)
                guard let poll = await bridge.pollQrLogin(sourceId: platform.sourceId, key: res.key) else { continue }
                if poll.status == "scanned" {
                    await MainActor.run { qrStatus = poll.message ?? "已扫码，请在手机端确认" }
                } else if poll.status == "expired" {
                    await MainActor.run {
                        qrExpired = true
                        qrStatus = "二维码已过期，请刷新"
                    }
                    break
                } else if poll.status == "confirmed" {
                    await MainActor.run {
                        qrKey = ""
                        onLoggedIn(poll.nickname ?? "已认证听友")
                        dismiss()
                    }
                    break
                }
            }
        }
    }

    private func decodePlatformImage(base64: String) -> Image? {
        guard let data = Data(base64Encoded: base64) else { return nil }
        #if canImport(UIKit)
        guard let ui = UIImage(data: data) else { return nil }
        return Image(uiImage: ui)
        #elseif canImport(AppKit)
        guard let ns = NSImage(data: data) else { return nil }
        return Image(nsImage: ns)
        #else
        return nil
        #endif
    }
}
