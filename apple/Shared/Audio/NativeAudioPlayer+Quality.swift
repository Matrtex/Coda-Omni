// Apple 端原生播放器动态音质目录加载与防抖单飞安全切音质扩展。

import AVFoundation
import Foundation

extension NativeAudioPlayer {
    /// 弹性切换播放音质：校验平台可用档位、单飞取消 + 160ms 防抖、同 URL 短路并无缝保持进度续播。
    public func switchQuality(to quality: String) async {
        let target = quality.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !target.isEmpty else { return }

        if let matched = availableQualities.first(where: { $0.id.lowercased() == target.lowercased() }),
           (!matched.available || !matched.selectable) {
            showToast(matched.reason ?? "当前曲目暂不支持该音质档位")
            return
        }

        let normalized = Self.normalizeQualityKey(target)
        preferredQuality = normalized
        UserDefaults.standard.set(normalized, forKey: Self.preferredQualityStorageKey)

        let targetLabel = availableQualities.first(where: { $0.id.lowercased() == target.lowercased() })?.title
            ?? MusicFormatters.formatQualityLabel(quality: normalized)

        guard let song = currentSong else {
            statusText = "已将默认音质设为 \(targetLabel)"
            showToast("已将默认音质设为 \(targetLabel)")
            return
        }
        if song.localFileUrl != nil {
            showToast("本地无损音频将始终按原文件播放")
            return
        }
        if song.sourceId == "local-showcase" {
            qualityLabel = targetLabel
            currentQualityId = target
            statusText = "已切换音质：\(qualityLabel)"
            showToast("已切换音质：\(qualityLabel)")
            return
        }

        qualitySwitchTask?.cancel()
        let resumeMs = positionMs
        let wasPlaying = isPlaying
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

            self.qualityLabel = resolved.qualityLabel
            self.currentQualityId = resolved.qualityId.isEmpty ? target : resolved.qualityId
            if let existing = self.currentAudioUrl, existing == resolved.url {
                self.statusText = "当前已是 \(resolved.qualityLabel) 流"
                self.showToast("当前已是 \(resolved.qualityLabel) 流")
                self.publishNowPlaying()
                return
            }

            self.currentAudioUrl = resolved.url
            self.player.replaceCurrentItem(with: self.makePlayerItem(url: streamUrl, headers: resolved.headers))
            if resumeMs > 500 {
                let seekTarget = CMTime(seconds: Double(resumeMs) / 1000.0, preferredTimescale: 600)
                _ = await self.player.seek(to: seekTarget, toleranceBefore: .zero, toleranceAfter: .zero)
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
            self.statusText = "已切换音质：\(resolved.qualityLabel)"
            self.showToast("已切换音质：\(resolved.qualityLabel)")
            self.publishNowPlaying()
        }
        qualitySwitchTask = switchTask
        await switchTask.value
    }

    func scheduleLoadTrackQualities(for song: SongModel) {
        qualitiesTask?.cancel()
        if song.localFileUrl != nil {
            availableQualities = [AudioQualityTier(id: "lossless", title: "本地原声", badge: "FLAC")]
            qualitySourceName = "本地离线"
            currentQualityId = "lossless"
            return
        }
        availableQualities = []
        qualitySourceName = ""
        qualitiesTask = Task { @MainActor [weak self] in
            guard let self else { return }
            let result = await self.bridge.fetchTrackQualities(song: song)
            guard !Task.isCancelled, self.currentSong?.songKey == song.songKey else { return }
            self.availableQualities = result.qualities
            if !result.sourceName.isEmpty {
                self.qualitySourceName = result.sourceName
            }
        }
    }

    static func normalizeQualityKey(_ raw: String) -> String {
        let cleaned = raw.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        if cleaned.isEmpty { return "lossless" }
        return cleaned == "high" ? "exhigh" : cleaned
    }
}
