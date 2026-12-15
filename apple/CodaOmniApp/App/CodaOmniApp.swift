// Apple 全端（iOS / iPadOS / iPod touch / macOS）SwiftUI 应用入口。

import SwiftUI

@main
struct CodaOmniApp: App {
    @StateObject private var audioPlayer = NativeAudioPlayer()

    var body: some Scene {
        WindowGroup {
            MainRootView()
                .environmentObject(audioPlayer)
                .modifier(OptionalColorSchemeModifier(scheme: ShowcaseLaunchOptions.forcedColorScheme))
        }
    }
}

private struct OptionalColorSchemeModifier: ViewModifier {
    let scheme: ColorScheme?

    @ViewBuilder
    func body(content: Content) -> some View {
        if let scheme {
            content.preferredColorScheme(scheme)
        } else {
            content
        }
    }
}
