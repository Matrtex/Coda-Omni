// Apple 端本地资料库持久化存储：管理收藏歌曲与听歌历史的 UserDefaults 读写。

import Foundation

public struct LocalLibraryStore {
    private static let favoritesKey = "coda_omni_apple_favorites"
    private static let historyKey = "coda_omni_apple_history"

    public init() {}

    public func loadFavorites() -> [SongModel] {
        guard let data = UserDefaults.standard.data(forKey: Self.favoritesKey),
              let decoded = try? JSONDecoder().decode([SongModel].self, from: data) else {
            return []
        }
        return decoded
    }

    public func loadHistory() -> [ListeningRecordModel] {
        guard let data = UserDefaults.standard.data(forKey: Self.historyKey),
              let decoded = try? JSONDecoder().decode([ListeningRecordModel].self, from: data) else {
            return []
        }
        return decoded
    }

    public func save(favorites: [SongModel], history: [ListeningRecordModel]) {
        if let favData = try? JSONEncoder().encode(favorites) {
            UserDefaults.standard.set(favData, forKey: Self.favoritesKey)
        }
        if let hisData = try? JSONEncoder().encode(history) {
            UserDefaults.standard.set(hisData, forKey: Self.historyKey)
        }
    }
}
