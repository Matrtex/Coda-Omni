// Apple 端系统媒体会话控制器：统一封装 AVAudioSession、锁屏/控制中心/灵动岛/CarPlay 媒体识别、路由名称与远程播控中心。

import AVFoundation
import Foundation
import MediaPlayer
#if canImport(UIKit)
import UIKit
#elseif canImport(AppKit)
import AppKit
#endif

@MainActor
public final class SystemMediaSession {
    public struct CommandHandlers: Sendable {
        public var onPlay: @MainActor () -> Void
        public var onPause: @MainActor () -> Void
        public var onTogglePlayPause: @MainActor () -> Void
        public var onNext: @MainActor () -> Void
        public var onPrevious: @MainActor () -> Void
        public var onSeek: @MainActor (Int) -> Void
        public var onToggleLike: (@MainActor () -> Void)?
        public var onRouteChanged: (@MainActor (String) -> Void)?
        public var isCurrentlyPlaying: @MainActor () -> Bool

        public init(
            onPlay: @escaping @MainActor () -> Void,
            onPause: @escaping @MainActor () -> Void,
            onTogglePlayPause: @escaping @MainActor () -> Void,
            onNext: @escaping @MainActor () -> Void,
            onPrevious: @escaping @MainActor () -> Void,
            onSeek: @escaping @MainActor (Int) -> Void,
            onToggleLike: (@MainActor () -> Void)? = nil,
            onRouteChanged: (@MainActor (String) -> Void)? = nil,
            isCurrentlyPlaying: @escaping @MainActor () -> Bool
        ) {
            self.onPlay = onPlay
            self.onPause = onPause
            self.onTogglePlayPause = onTogglePlayPause
            self.onNext = onNext
            self.onPrevious = onPrevious
            self.onSeek = onSeek
            self.onToggleLike = onToggleLike
            self.onRouteChanged = onRouteChanged
            self.isCurrentlyPlaying = isCurrentlyPlaying
        }
    }

    private var interruptionObserver: NSObjectProtocol?
    private var routeChangeObserver: NSObjectProtocol?
    private var resumeAfterInterruption = false

    public init() {}

    public func configure(handlers: CommandHandlers) {
        configureAudioSession(handlers: handlers)
        configureRemoteCommands(handlers: handlers)
    }

    public func activateAudioSession() {
        #if os(iOS)
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(.playback, mode: .default, policy: .longFormAudio, options: [])
        } catch {
            try? session.setCategory(.playback, mode: .default)
        }
        try? session.setActive(true)
        #endif
    }

    /// 读取当前系统真实音频输出设备名称（如 AirPods Pro、CarPlay、iPhone 扬声器或 macOS 原生音频）。
    public func currentAudioOutputName() -> String {
        #if os(iOS)
        if let output = AVAudioSession.sharedInstance().currentRoute.outputs.first {
            let trimmed = output.portName.trimmingCharacters(in: .whitespacesAndNewlines)
            if !trimmed.isEmpty { return trimmed }
            switch output.portType {
            case .bluetoothA2DP, .bluetoothLE, .bluetoothHFP: return "蓝牙音频"
            case .headphones, .headsetMic: return "有线耳机"
            case .airPlay: return "隔空播放"
            case .carAudio: return "CarPlay 车载"
            case .usbAudio: return "USB DAC"
            default: return "iPhone 扬声器"
            }
        }
        return "iOS 原生音频"
        #elseif os(macOS)
        return "macOS 原生音频"
        #else
        return "原生音频"
        #endif
    }

    public func makeArtwork(from data: Data) -> MPMediaItemArtwork? {
        #if canImport(UIKit)
        guard let img = UIImage(data: data) else { return nil }
        return MPMediaItemArtwork(boundsSize: img.size) { _ in img }
        #elseif canImport(AppKit)
        guard let img = NSImage(data: data) else { return nil }
        return MPMediaItemArtwork(boundsSize: img.size) { _ in img }
        #else
        return nil
        #endif
    }

    public func publishNowPlaying(
        song: SongModel?,
        durationMs: Int,
        positionMs: Int,
        isPlaying: Bool,
        isFavorite: Bool = false,
        cursor: Int,
        queueCount: Int,
        artwork: MPMediaItemArtwork?
    ) {
        let center = MPNowPlayingInfoCenter.default()
        MPRemoteCommandCenter.shared().likeCommand.isActive = isFavorite
        guard let song else {
            center.nowPlayingInfo = nil
            center.playbackState = .stopped
            return
        }
        var info: [String: Any] = [
            MPMediaItemPropertyTitle: song.title,
            MPMediaItemPropertyArtist: song.artistText,
            MPMediaItemPropertyAlbumTitle: song.albumName.isEmpty ? song.artistText : song.albumName,
            MPMediaItemPropertyPlaybackDuration: Double(durationMs) / 1000.0,
            MPNowPlayingInfoPropertyElapsedPlaybackTime: Double(positionMs) / 1000.0,
            MPNowPlayingInfoPropertyPlaybackRate: isPlaying ? 1.0 : 0.0,
            MPNowPlayingInfoPropertyDefaultPlaybackRate: 1.0,
            MPNowPlayingInfoPropertyIsLiveStream: false,
            MPNowPlayingInfoPropertyMediaType: MPNowPlayingInfoMediaType.audio.rawValue,
            MPNowPlayingInfoPropertyPlaybackQueueIndex: max(0, cursor),
            MPNowPlayingInfoPropertyPlaybackQueueCount: max(1, queueCount),
        ]
        if let artwork {
            info[MPMediaItemPropertyArtwork] = artwork
        }
        center.nowPlayingInfo = info
        center.playbackState = isPlaying ? .playing : .paused
    }

    private func configureAudioSession(handlers: CommandHandlers) {
        #if os(iOS)
        let session = AVAudioSession.sharedInstance()
        do {
            try session.setCategory(
                .playback,
                mode: .default,
                policy: .longFormAudio,
                options: []
            )
        } catch {
            try? session.setCategory(.playback, mode: .default)
        }
        try? session.setActive(true)
        UIApplication.shared.beginReceivingRemoteControlEvents()

        interruptionObserver = NotificationCenter.default.addObserver(
            forName: AVAudioSession.interruptionNotification,
            object: session,
            queue: .main
        ) { [weak self] note in
            guard let info = note.userInfo,
                  let rawType = info[AVAudioSessionInterruptionTypeKey] as? UInt,
                  let type = AVAudioSession.InterruptionType(rawValue: rawType) else { return }
            let rawOpt = info[AVAudioSessionInterruptionOptionKey] as? UInt ?? 0
            Task { @MainActor [weak self] in
                guard let self else { return }
                if type == .began {
                    self.resumeAfterInterruption = handlers.isCurrentlyPlaying()
                    if self.resumeAfterInterruption { handlers.onPause() }
                } else if type == .ended {
                    let opts = AVAudioSession.InterruptionOptions(rawValue: rawOpt)
                    if self.resumeAfterInterruption && opts.contains(.shouldResume) {
                        handlers.onPlay()
                    }
                    self.resumeAfterInterruption = false
                }
            }
        }

        routeChangeObserver = NotificationCenter.default.addObserver(
            forName: AVAudioSession.routeChangeNotification,
            object: session,
            queue: .main
        ) { [weak self] note in
            let rawReason = note.userInfo?[AVAudioSessionRouteChangeReasonKey] as? UInt
            let isUnplugged = rawReason.flatMap(AVAudioSession.RouteChangeReason.init(rawValue:)) == .oldDeviceUnavailable
            Task { @MainActor [weak self] in
                guard let self else { return }
                if isUnplugged && handlers.isCurrentlyPlaying() {
                    handlers.onPause()
                }
                handlers.onRouteChanged?(self.currentAudioOutputName())
            }
        }
        #endif
    }

    private func configureRemoteCommands(handlers: CommandHandlers) {
        let center = MPRemoteCommandCenter.shared()
        center.playCommand.isEnabled = true
        center.pauseCommand.isEnabled = true
        center.togglePlayPauseCommand.isEnabled = true
        center.nextTrackCommand.isEnabled = true
        center.previousTrackCommand.isEnabled = true
        center.changePlaybackPositionCommand.isEnabled = true
        center.likeCommand.isEnabled = handlers.onToggleLike != nil
        center.likeCommand.localizedTitle = "我喜欢"

        center.playCommand.addTarget { _ in
            Task { @MainActor in handlers.onPlay() }
            return .success
        }
        center.pauseCommand.addTarget { _ in
            Task { @MainActor in handlers.onPause() }
            return .success
        }
        center.togglePlayPauseCommand.addTarget { _ in
            Task { @MainActor in handlers.onTogglePlayPause() }
            return .success
        }
        center.nextTrackCommand.addTarget { _ in
            Task { @MainActor in handlers.onNext() }
            return .success
        }
        center.previousTrackCommand.addTarget { _ in
            Task { @MainActor in handlers.onPrevious() }
            return .success
        }
        center.changePlaybackPositionCommand.addTarget { event in
            guard let posEvent = event as? MPChangePlaybackPositionCommandEvent else { return .commandFailed }
            let targetMs = Int(posEvent.positionTime * 1000.0)
            Task { @MainActor in handlers.onSeek(targetMs) }
            return .success
        }
        if let onToggleLike = handlers.onToggleLike {
            center.likeCommand.addTarget { _ in
                Task { @MainActor in onToggleLike() }
                return .success
            }
        }
    }
}
