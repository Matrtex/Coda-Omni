// Apple 端原生播放器动态音质目录加载与防抖单飞安全切音质扩展。

import AVFoundation
import Foundation

extension NativeAudioPlayer {
    /// 弹性切换播放音质：校验平台可用档位、单飞取消 + 160ms 防抖、同 URL 短路并无缝保持进度续播。
    public func switchQuality(to quality: String) async {
        let target = quality.trimmingCharacters(in: .whitespacesAndNewlines)
        guard let song = currentSong,
              let matched = availableQualities.first(where: { $0.id == target }) else { return }
        guard matched.available && matched.selectable else {
            showToast(matched.reason ?? "当前曲目暂不支持该音质档位")
            return
        }
        let targetLabel = matched.title
        qualitySwitchTask?.cancel()
        let switchTask = Task { @MainActor [weak self] in
            try? await Task.sleep(nanoseconds: 160_000_000)
            guard let self, !Task.isCancelled, self.currentSong?.songKey == song.songKey else { return }

            let resolved = await self.bridge.resolveAudioFull(
                song: song,
                quality: target,
                allowQualityDowngrade: false,
                allowCrossSourceFallback: false
            )
            guard !Task.isCancelled, self.currentSong?.songKey == song.songKey else { return }

            guard let resolved, !resolved.unavailable, !resolved.url.isEmpty, let streamUrl = URL(string: resolved.url) else {
                self.showToast(resolved?.unavailableMessage ?? "当前曲目暂不支持 \(targetLabel)")
                return
            }
            if let issue = resolved.qualitySwitchIssue(for: matched) {
                self.showToast(issue)
                return
            }

            self.preferredQuality = target
            UserDefaults.standard.set(target, forKey: Self.preferredQualityStorageKey)
            self.resolvedQualityLabel = resolved.qualityLabel
            self.currentQualityId = target
            if let existing = self.currentAudioUrl, existing == resolved.url {
                self.statusText = "当前已是 \(self.qualityLabel) 流"
                self.showToast(self.statusText)
                self.publishNowPlaying()
                return
            }

            let resumeMs = self.positionMs
            let wasPlaying = self.isPlaying
            self.currentAudioUrl = resolved.url
            self.player.replaceCurrentItem(with: self.makePlayerItem(url: streamUrl, headers: resolved.headers))
            if resumeMs > 500 {
                let seekTarget = CMTime(seconds: Double(resumeMs) / 1000.0, preferredTimescale: 600)
                _ = await self.player.seek(to: seekTarget, toleranceBefore: .zero, toleranceAfter: .zero)
                guard !Task.isCancelled, self.currentSong?.songKey == song.songKey else { return }
                self.positionMs = resumeMs
            }
            if wasPlaying {
                self.mediaSession.activateAudioSession()
                self.player.play()
                self.isPlaying = true
            } else {
                self.player.pause()
                self.isPlaying = false
            }
            self.statusText = "已切换音质：\(self.qualityLabel)"
            self.showToast(self.statusText)
            self.publishNowPlaying()
        }
        qualitySwitchTask = switchTask
        await switchTask.value
    }

    func resetTrackQuality() {
        qualitiesTask?.cancel()
        qualitiesTask = nil
        qualitySwitchTask?.cancel()
        qualitySwitchTask = nil
        currentAudioUrl = nil
        currentQualityId = ""
        resolvedQualityLabel = ""
        isResolvingQuality = false
        qualityInfo = TrackQualitiesResult(sourceId: "")
        qualitySourceName = ""
    }

    func scheduleLoadTrackQualities(for song: SongModel) {
        qualitiesTask = Task { @MainActor [weak self] in
            guard let self, !Task.isCancelled else { return }
            let result = await self.bridge.fetchTrackQualities(song: song)
            guard !Task.isCancelled, self.currentSong?.songKey == song.songKey else { return }
            self.qualityInfo = result
            if !result.sourceName.isEmpty {
                self.qualitySourceName = result.sourceName
            }
        }
    }
}
