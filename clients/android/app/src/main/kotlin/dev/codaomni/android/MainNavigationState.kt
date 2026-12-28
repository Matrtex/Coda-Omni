// Android 主界面导航与二级子页状态机：保持抽屉入口独立于底部标签，返回时精准恢复来源标签。

package dev.codaomni.android

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.listSaver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import dev.codaomni.android.ui.components.ProfileSubpage

internal const val TAB_HOME = "home"
internal const val TAB_DISCOVER = "discover"
internal const val TAB_PROFILE = "plugins"
internal const val TAB_SEARCH = "search"

internal class MainNavigationState(
    initialTab: String = TAB_HOME,
    initialSubpage: ProfileSubpage = ProfileSubpage.NONE,
) {
    var activeTab by mutableStateOf(initialTab)
        private set

    var activeSubpage by mutableStateOf(initialSubpage)
        private set

    val hasSubpage: Boolean
        get() = activeSubpage != ProfileSubpage.NONE

    /** 从底栏切换主标签时收起当前子页，避免旧子页遮挡目标标签。 */
    fun selectTab(tab: String) {
        activeSubpage = ProfileSubpage.NONE
        activeTab = tab
    }

    /** 打开二级子页时保留来源标签，不强制将底栏切到「我的」。 */
    fun openSubpage(subpage: ProfileSubpage) {
        activeSubpage = subpage
    }

    /** 关闭当前二级子页，直接恢复触发前的来源标签。 */
    fun closeSubpage(): Boolean {
        if (activeSubpage == ProfileSubpage.NONE) return false
        activeSubpage = ProfileSubpage.NONE
        return true
    }

    /** 处理顶层返回：先关闭二级子页，再将非主页标签回退到主页。 */
    fun handleBack(): Boolean {
        if (closeSubpage()) return true
        if (activeTab != TAB_HOME) {
            activeTab = TAB_HOME
            return true
        }
        return false
    }

    companion object {
        val Saver: Saver<MainNavigationState, Any> = listSaver(
            save = { listOf(it.activeTab, it.activeSubpage.name) },
            restore = { saved ->
                val tab = saved.getOrNull(0) ?: TAB_HOME
                val subpageName = saved.getOrNull(1) ?: ProfileSubpage.NONE.name
                val subpage = ProfileSubpage.entries.firstOrNull { it.name == subpageName } ?: ProfileSubpage.NONE
                MainNavigationState(tab, subpage)
            },
        )
    }
}

@Composable
internal fun rememberMainNavigationState(
    initialTab: String = TAB_HOME,
    initialSubpage: ProfileSubpage = ProfileSubpage.NONE,
): MainNavigationState = rememberSaveable(saver = MainNavigationState.Saver) {
    MainNavigationState(initialTab, initialSubpage)
}
