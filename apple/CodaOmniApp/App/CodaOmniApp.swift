// Apple 全端（iOS / iPadOS / iPod touch / macOS）SwiftUI 应用入口。

import SwiftUI

@main
struct CodaOmniApp: App {
    @StateObject private var audioPlayer = NativeAudioPlayer()

    var body: some Scene {
        WindowGroup {
            MainRootView()
                .environmentObject(audioPlayer)
                .preferredColorScheme(.dark)
        }
    }
}
