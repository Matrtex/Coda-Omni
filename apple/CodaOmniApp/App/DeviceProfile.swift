// Apple 设备形态与低内存性能探测：专项适配 iPod touch（第 7 代）4 英寸小屏与 2GB 内存。

import Foundation
import SwiftUI

public enum DeviceProfile {
    /// 识别 2GB RAM 以下设备（含 iPod touch 7 代与老款 SE），自动降低流光背景渲染开销。
    public static var isLowMemoryDevice: Bool {
        ProcessInfo.processInfo.physicalMemory <= 2_500_000_000
    }

    /// 根据当前容器宽度判断是否为 4 英寸 iPod touch 紧凑屏（<= 320pt）。
    public static func isCompactIPodTouch(width: CGFloat) -> Bool {
        width <= 340
    }

    public static func horizontalPagePadding(width: CGFloat) -> CGFloat {
        if isCompactIPodTouch(width: width) { return 14 }
        return width < 768 ? 20 : 24
    }
}
