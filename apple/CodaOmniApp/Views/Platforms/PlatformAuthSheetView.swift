// Apple 全端液态玻璃通用登录面板：完全由已下载插件元数据驱动，支持扫码/多渠道、手机号短信、账号密码、官方网页登录与 Cookie。

import CoreImage
import CoreImage.CIFilterBuiltins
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
    @State private var qrUrl: String?
    @State private var qrRendered: Image?
    @State private var qrStatus = "正在生成高清二维码…"
    @State private var qrExpired = false
    @State private var countryCode = "86"
    @State private var phone = ""
    @State private var smsCode = ""
    @State private var smsCooldown = 0
    @State private var accountInput = ""
    @State private var passwordInput = ""
    @State private var showPassword = false
    @State private var cookieText = ""
    @State private var busy = false
    @State private var noticeMsg = ""
    @State private var noticeIsError = false
    @State private var pollTask: Task<Void, Never>?

    private var spec: CodaLiquidGlassSpec {
        CodaLiquidGlassSpec.resolved(for: colorScheme)
    }

    init(bridge: BridgeClient, platform: PlatformAccountSummary, onLoggedIn: @escaping (String) -> Void) {
        self.bridge = bridge
        self.platform = platform
        self.onLoggedIn = onLoggedIn
        let initMode: String
        if platform.supportsQr {
            initMode = "qr"
        } else if platform.supportsWebLogin {
            initMode = "web"
        } else if platform.supportsSms {
            initMode = "sms"
        } else if platform.supportsPassword {
            initMode = "password"
        } else {
            initMode = "cookie"
        }
        _mode = State(initialValue: initMode)
        _selectedChannel = State(initialValue: platform.qrChannels.first?.id ?? "")
    }

    var body: some View {
        NavigationView {
            ScrollView {
                VStack(spacing: 16) {
                    HStack(spacing: 12) {
                        PlatformLogoView(
                            sourceId: platform.sourceId,
                            name: platform.name,
                            iconUrl: platform.iconUrl,
                            brandColorHex: platform.brandColor,
                            glyph: platform.glyph,
                            size: 42,
                            radius: 11
                        )
                        VStack(alignment: .leading, spacing: 2) {
                            Text("登录 \(platform.name)")
                                .font(.headline)
                                .foregroundColor(spec.primaryInk)
                            Text("凭据仅保存在本机应用沙盒中，登录后同步个人歌单与权限内音质。")
                                .font(.caption)
                                .foregroundColor(.secondary)
                        }
                        Spacer(minLength: 0)
                    }

                    Picker("登录方式", selection: $mode) {
                        if platform.supportsQr { Text("扫码登录").tag("qr") }
                        if platform.supportsSms { Text("手机号").tag("sms") }
                        if platform.supportsPassword { Text("账号密码").tag("password") }
                        if platform.supportsWebLogin {
                            Text(platform.webLoginTitle ?? "官方网页").tag("web")
                        }
                        if platform.supportsCookie && !platform.supportsWebLogin {
                            Text("Cookie").tag("cookie")
                        }
                    }
                    .pickerStyle(.segmented)
                    .onChange(of: mode) { next in
                        noticeMsg = ""
                        noticeIsError = false
                        if next == "qr" { startQrFlow() } else { stopPolling() }
                    }

                    switch mode {
                    case "qr": qrSection
                    case "sms": smsSection
                    case "password": passwordSection
                    case "web": webLoginSection
                    default: cookieSection
                    }

                    if !noticeMsg.isEmpty {
                        Text(noticeMsg)
                            .font(.caption)
                            .foregroundColor(noticeIsError ? .red : .green)
                            .multilineTextAlignment(.center)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 8)
                            .frame(maxWidth: .infinity)
                            .background((noticeIsError ? Color.red : Color.green).opacity(0.12), in: IosSquircleShape(radius: 12))
                    }
                }
                .padding(20)
            }
            .navigationTitle("账号授权")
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
        .frame(minWidth: 440, minHeight: 540)
        #endif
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
                RoundedRectangle(cornerRadius: 20, style: .continuous)
                    .fill(Color.white)
                    .frame(width: 214, height: 214)
                    .shadow(color: .black.opacity(0.14), radius: 14, y: 6)

                if let rendered = qrRendered {
                    rendered
                        .interpolation(.none)
                        .resizable()
                        .scaledToFit()
                        .frame(width: 188, height: 188)
                        .transition(.opacity)
                } else if !qrExpired {
                    ProgressView()
                } else {
                    Text("二维码已失效")
                        .font(.caption)
                        .foregroundColor(.secondary)
                }
            }
            .animation(.easeInOut(duration: 0.18), value: qrRendered != nil)

            Text(qrStatus)
                .font(.footnote)
                .foregroundColor(.secondary)
                .multilineTextAlignment(.center)
                .frame(minHeight: 34)

            if let target = qrUrl ?? platform.webLoginUrl, let url = URL(string: target) {
                Button(action: {
                    openURL(url)
                    noticeMsg = "正在打开官方授权页面…"
                    noticeIsError = false
                }) {
                    Label("打开官方授权页面", systemImage: "arrow.up.forward.app.fill")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(spec.accentForegroundInk)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 11)
                        .background(spec.accentColor, in: Capsule())
                }
                .buttonStyle(LiquidGlassButtonStyle())
            }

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
                    .frame(width: 58)
                    .textFieldStyle(.roundedBorder)
                TextField("输入手机号", text: $phone)
                    .textFieldStyle(.roundedBorder)
            }
            HStack(spacing: 8) {
                TextField("输入短信验证码", text: $smsCode)
                    .textFieldStyle(.roundedBorder)
                Button(smsCooldown > 0 ? "\(smsCooldown)s" : "获取验证码") {
                    Task {
                        busy = true
                        let res = await bridge.sendSmsCodeDetailed(sourceId: platform.sourceId, phone: phone, countryCode: countryCode)
                        noticeMsg = res.message
                        noticeIsError = !res.ok
                        if res.ok { startSmsCountdown() }
                        busy = false
                    }
                }
                .buttonStyle(.bordered)
                .disabled(smsCooldown > 0 || busy || phone.trimmingCharacters(in: .whitespaces).count < 6)
            }
            Button(action: {
                Task {
                    busy = true
                    let res = await bridge.smsLoginDetailed(sourceId: platform.sourceId, phone: phone, code: smsCode, countryCode: countryCode)
                    busy = false
                    if res.ok {
                        onLoggedIn(res.nickname ?? "已认证听友")
                        dismiss()
                    } else {
                        noticeMsg = res.message
                        noticeIsError = true
                    }
                }
            }) {
                Text(busy ? "正在验证…" : "验证并登录")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.accentForegroundInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 11)
                    .background(spec.accentColor, in: Capsule())
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .disabled(busy || phone.isEmpty || smsCode.isEmpty)
        }
    }

    private var passwordSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            HStack(spacing: 8) {
                if !accountInput.contains("@") {
                    TextField("86", text: $countryCode)
                        .frame(width: 58)
                        .textFieldStyle(.roundedBorder)
                }
                TextField("手机号 / 邮箱 / 平台账号", text: $accountInput)
                    .textFieldStyle(.roundedBorder)
            }
            HStack(spacing: 8) {
                if showPassword {
                    TextField("输入账号密码", text: $passwordInput)
                        .textFieldStyle(.roundedBorder)
                } else {
                    SecureField("输入账号密码", text: $passwordInput)
                        .textFieldStyle(.roundedBorder)
                }
                Button(action: { showPassword.toggle() }) {
                    Image(systemName: showPassword ? "eye.slash" : "eye")
                        .foregroundColor(.secondary)
                }
                .buttonStyle(.plain)
            }
            Text("密码在本地沙盒摘要后直连平台官方接口校验，Coda-Omni 绝不保存明文密码。")
                .font(.caption2)
                .foregroundColor(.secondary)
            Button(action: {
                Task {
                    busy = true
                    let res = await bridge.passwordLogin(sourceId: platform.sourceId, account: accountInput, password: passwordInput, countryCode: countryCode)
                    busy = false
                    if res.ok {
                        onLoggedIn(res.nickname ?? "已认证听友")
                        dismiss()
                    } else {
                        noticeMsg = res.message
                        noticeIsError = true
                    }
                }
            }) {
                Text(busy ? "正在登录…" : "账号密码登录")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.accentForegroundInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 11)
                    .background(spec.accentColor, in: Capsule())
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .disabled(busy || accountInput.isEmpty || passwordInput.isEmpty)
        }
    }

    private var webLoginSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(platform.webLoginHint ?? "1. 打开「\(platform.name)」官方登录页完成登录，随后粘贴凭据以同步歌单与权限。")
                .font(.caption)
                .foregroundColor(.secondary)

            if let urlStr = platform.webLoginUrl, let url = URL(string: urlStr) {
                Button(action: {
                    openURL(url)
                    noticeMsg = "已打开官方登录页面"
                    noticeIsError = false
                }) {
                    Label("打开 \(platform.name) 官方登录页", systemImage: "safari")
                        .font(.subheadline.weight(.semibold))
                        .foregroundColor(spec.accentForegroundInk)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 11)
                        .background(spec.accentColor, in: Capsule())
                }
                .buttonStyle(LiquidGlassButtonStyle())
            }

            if let script = platform.webLoginExtractScript, !script.isEmpty {
                Button(action: {
                    copyToPasteboard(script)
                    noticeMsg = "已复制提取命令，请在浏览器控制台粘贴运行获取令牌"
                    noticeIsError = false
                }) {
                    Label("复制凭据提取命令", systemImage: "doc.on.doc")
                        .font(.caption.weight(.semibold))
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 9)
                        .background(spec.chipBg, in: Capsule())
                        .foregroundColor(spec.primaryInk)
                }
                .buttonStyle(LiquidGlassButtonStyle())
            }

            Text(platform.webLoginTokenLabel ?? "2. 粘贴登录凭据或完整 Cookie：")
                .font(.caption)
                .foregroundColor(.secondary)
            TextEditor(text: $cookieText)
                .frame(height: 96)
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.secondary.opacity(0.25), lineWidth: 1))
            Button(action: { submitCookie() }) {
                Text(busy ? "验证中…" : "验证并登录")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.accentForegroundInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 11)
                    .background(spec.accentColor, in: Capsule())
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .disabled(busy || cookieText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
    }

    private var cookieSection: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("粘贴该平台的完整 Cookie 或授权令牌字符串：")
                .font(.caption)
                .foregroundColor(.secondary)
            TextEditor(text: $cookieText)
                .frame(height: 110)
                .overlay(RoundedRectangle(cornerRadius: 10).stroke(Color.secondary.opacity(0.25), lineWidth: 1))
            Button(action: { submitCookie() }) {
                Text(busy ? "验证中…" : "保存凭据并登录")
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(spec.accentForegroundInk)
                    .frame(maxWidth: .infinity)
                    .padding(.vertical, 11)
                    .background(spec.accentColor, in: Capsule())
            }
            .buttonStyle(LiquidGlassButtonStyle())
            .disabled(busy || cookieText.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
        }
    }

    private func copyToPasteboard(_ text: String) {
        #if canImport(UIKit)
        UIPasteboard.general.string = text
        #elseif canImport(AppKit)
        NSPasteboard.general.clearContents()
        NSPasteboard.general.setString(text, forType: .string)
        #endif
    }

    private func submitCookie() {
        Task {
            busy = true
            let nick = await bridge.cookieLogin(sourceId: platform.sourceId, cookie: cookieText)
            busy = false
            if let nick {
                onLoggedIn(nick)
                dismiss()
            } else {
                noticeMsg = "凭据校验失败或已过期，请重新获取后重试"
                noticeIsError = true
            }
        }
    }

    private func startSmsCountdown() {
        smsCooldown = 60
        Task {
            while smsCooldown > 0 {
                try? await Task.sleep(nanoseconds: 1_000_000_000)
                await MainActor.run { if smsCooldown > 0 { smsCooldown -= 1 } }
            }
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
        qrRendered = nil
        qrUrl = nil
        noticeMsg = ""
        noticeIsError = false
        qrStatus = "正在生成高清二维码…"
        pollTask = Task {
            guard let res = await bridge.createQrLogin(sourceId: platform.sourceId, channel: selectedChannel) else {
                await MainActor.run {
                    qrExpired = true
                    qrStatus = "生成二维码失败，请检查网络或改用其他登录方式"
                }
                return
            }
            let renderedImg: Image? = res.imageBase64.flatMap { decodePlatformImage(base64: $0) }
                ?? res.url.flatMap { generateQrImage(from: $0) }
            await MainActor.run {
                qrKey = res.key
                qrUrl = res.url
                qrRendered = renderedImg
                qrStatus = res.prompt ?? "请使用对应客户端扫码确认登录"
                qrExpired = renderedImg == nil
            }
            while !Task.isCancelled && !res.key.isEmpty {
                try? await Task.sleep(nanoseconds: 1_500_000_000)
                guard let poll = await bridge.pollQrLogin(sourceId: platform.sourceId, key: res.key) else { continue }
                if poll.status == "scanned" {
                    await MainActor.run { qrStatus = poll.message ?? "已扫码，请在手机端确认" }
                } else if poll.status == "expired" {
                    await MainActor.run {
                        qrExpired = true
                        qrStatus = poll.message ?? "二维码已过期，请刷新"
                    }
                    break
                } else if poll.status == "error" {
                    await MainActor.run {
                        noticeMsg = poll.message ?? "扫码登录异常"
                        noticeIsError = true
                    }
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

    private func generateQrImage(from text: String) -> Image? {
        let context = CIContext()
        let filter = CIFilter.qrCodeGenerator()
        filter.message = Data(text.utf8)
        filter.correctionLevel = "M"
        guard let output = filter.outputImage else { return nil }
        let scaled = output.transformed(by: CGAffineTransform(scaleX: 8, y: 8))
        guard let cgImage = context.createCGImage(scaled, from: scaled.extent) else { return nil }
        return Image(decorative: cgImage, scale: 1.0)
    }
}
