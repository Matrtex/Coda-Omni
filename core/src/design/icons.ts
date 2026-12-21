// 全平台统一 Coda-Omni 极简几何矢量图标体系（24×24 网格，纯净单色剪影与利落线条，零冗余装饰）与官方平台注册表。

export type CodaIconName =
  | 'home'
  | 'search'
  | 'explore'
  | 'nowPlaying'
  | 'liked'
  | 'report'
  | 'allPlatforms'
  | 'library'
  | 'coverFlow'
  | 'platforms'
  | 'localMusic'
  | 'desktopLyrics'
  | 'settings'
  | 'themeLight'
  | 'themeDark';

export interface CodaIconDot {
  cx: number;
  cy: number;
  r: number;
  accent?: boolean;
}

export interface CodaIconSpec {
  /** 兼容保留字段（极简风格下保持为空，杜绝杂乱双层灰底） */
  duotonePaths: string[];
  /** 主轮廓极简圆角线条（strokeWidth=1.9, round cap/join） */
  strokePaths: string[];
  /** 实心极简剪影路径（采用 evenodd 镂空规则，媲美原生 SF Symbols 质感） */
  filledPaths?: string[];
  /** 可选极简圆点 */
  dots?: CodaIconDot[];
}

export const CODA_ICON_SPECS: Record<CodaIconName, CodaIconSpec> = {
  // 主页：极简实心房屋剪影 + 干净拱门镂空
  home: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 12,3.6 L 3.8,10.6 C 3.3,11.0 3.6,11.8 4.3,11.8 H 5.6 V 18.8 C 5.6,19.7 6.3,20.4 7.2,20.4 H 10.0 V 15.2 C 10.0,14.5 10.6,14.0 11.3,14.0 H 12.7 C 13.4,14.0 14.0,14.5 14.0,15.2 V 20.4 H 16.8 C 17.7,20.4 18.4,19.7 18.4,18.8 V 11.8 H 19.7 C 20.4,11.8 20.7,11.0 20.2,10.6 Z',
    ],
  },

  // 搜索发现：纯净单线圆镜 + 利落导柄
  search: {
    duotonePaths: [],
    strokePaths: [
      'M 10.8,4.5 A 6.3,6.3 0 1 0 10.8,17.1 A 6.3,6.3 0 1 0 10.8,4.5 Z',
      'M 15.5,15.5 L 19.8,19.8',
    ],
  },

  // 探索：极简实心指南针圆盘 + 菱形指针镂空
  explore: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 12,3.6 A 8.4,8.4 0 1 0 12,20.4 A 8.4,8.4 0 1 0 12,3.6 Z M 15.4,8.6 L 13.6,13.6 L 8.6,15.4 L 10.4,10.4 Z',
    ],
  },

  // 正在播放：极简三根圆头声波律动柱（零冗余外框）
  nowPlaying: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 5.4,10.0 A 1.4,1.4 0 0 1 8.2,10.0 V 18.0 A 1.4,1.4 0 0 1 5.4,18.0 Z',
      'M 10.6,5.6 A 1.4,1.4 0 0 1 13.4,5.6 V 18.0 A 1.4,1.4 0 0 1 10.6,18.0 Z',
      'M 15.8,8.4 A 1.4,1.4 0 0 1 18.6,8.4 V 18.0 A 1.4,1.4 0 0 1 15.8,18.0 Z',
    ],
  },

  // 我喜欢的音乐：极简纯净实心爱心剪影
  liked: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 12,20.2 C 12,20.2 4.0,15.1 4.0,9.4 C 4.0,6.4 6.3,4.2 9.1,4.2 C 10.7,4.2 12,5.3 12,5.3 C 12,5.3 13.3,4.2 14.9,4.2 C 17.7,4.2 20.0,6.4 20.0,9.4 C 20.0,15.1 12,20.2 12,20.2 Z',
    ],
  },

  // 听歌报告 / 最近播放：极简实心时钟圆盘 + 清晰指针镂空
  report: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 12,3.6 A 8.4,8.4 0 1 0 12,20.4 A 8.4,8.4 0 1 0 12,3.6 Z M 11.1,7.5 C 11.1,7.0 11.5,6.6 12.0,6.6 C 12.5,6.6 12.9,7.0 12.9,7.5 V 11.6 L 15.6,13.2 C 16.0,13.5 16.2,14.0 15.9,14.5 C 15.6,14.9 15.1,15.0 14.6,14.7 L 11.5,12.8 C 11.3,12.6 11.1,12.3 11.1,12.0 Z',
    ],
  },

  // 全部平台：纯净四格圆角方阵
  allPlatforms: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 5.6,4.2 H 9.0 A 1.6,1.6 0 0 1 10.6,5.8 V 9.2 A 1.6,1.6 0 0 1 9.0,10.8 H 5.6 A 1.6,1.6 0 0 1 4.0,9.2 V 5.8 A 1.6,1.6 0 0 1 5.6,4.2 Z',
      'M 15.0,4.2 H 18.4 A 1.6,1.6 0 0 1 20.0,5.8 V 9.2 A 1.6,1.6 0 0 1 18.4,10.8 H 15.0 A 1.6,1.6 0 0 1 13.4,9.2 V 5.8 A 1.6,1.6 0 0 1 15.0,4.2 Z',
      'M 5.6,13.4 H 9.0 A 1.6,1.6 0 0 1 10.6,15.0 V 18.4 A 1.6,1.6 0 0 1 9.0,20.0 H 5.6 A 1.6,1.6 0 0 1 4.0,18.4 V 15.0 A 1.6,1.6 0 0 1 5.6,13.4 Z',
      'M 15.0,13.4 H 18.4 A 1.6,1.6 0 0 1 20.0,15.0 V 18.4 A 1.6,1.6 0 0 1 18.4,20.0 H 15.0 A 1.6,1.6 0 0 1 13.4,18.4 V 15.0 A 1.6,1.6 0 0 1 15.0,13.4 Z',
    ],
  },

  // 音乐库：极简圆角唱片盒 + 清晰音符镂空
  library: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 6.8,4.0 H 17.2 A 2.6,2.6 0 0 1 19.8,6.6 V 17.4 A 2.6,2.6 0 0 1 17.2,20.0 H 6.8 A 2.6,2.6 0 0 1 4.2,17.4 V 6.6 A 2.6,2.6 0 0 1 6.8,4.0 Z M 15.2,7.6 L 10.4,8.7 V 14.0 A 1.9,1.9 0 1 0 11.8,15.8 V 10.5 L 14.4,9.9 V 13.1 A 1.9,1.9 0 1 0 15.8,14.9 V 8.3 C 15.8,7.9 15.5,7.5 15.2,7.6 Z',
    ],
  },

  // 封面流：纯净中央唱片 + 两侧简线
  coverFlow: {
    duotonePaths: [],
    strokePaths: ['M 4.2,7.4 V 16.6', 'M 19.8,7.4 V 16.6'],
    filledPaths: [
      'M 9.2,4.8 H 14.8 A 2.0,2.0 0 0 1 16.8,6.8 V 17.2 A 2.0,2.0 0 0 1 14.8,19.2 H 9.2 A 2.0,2.0 0 0 1 7.2,17.2 V 6.8 A 2.0,2.0 0 0 1 9.2,4.8 Z',
    ],
  },

  // 平台与账号：纯净极简个人头像剪影
  platforms: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 12,4.2 A 3.7,3.7 0 1 0 12,11.6 A 3.7,3.7 0 1 0 12,4.2 Z',
      'M 5.0,19.4 C 5.5,15.6 8.4,13.6 12,13.6 C 15.6,13.6 18.5,15.6 19.0,19.4 C 19.1,19.9 18.7,20.3 18.1,20.3 H 5.9 C 5.3,20.3 4.9,19.9 5.0,19.4 Z',
    ],
  },

  // 本地无损音乐：极简圆盘下载剪影
  localMusic: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 12,3.6 A 8.4,8.4 0 1 0 12,20.4 A 8.4,8.4 0 1 0 12,3.6 Z M 11.1,7.6 C 11.1,7.1 11.5,6.7 12,6.7 C 12.5,6.7 12.9,7.1 12.9,7.6 V 13.0 L 14.8,11.1 C 15.1,10.8 15.7,10.8 16.0,11.1 C 16.3,11.4 16.3,12.0 16.0,12.3 L 12.6,15.7 C 12.3,16.0 11.7,16.0 11.4,15.7 L 8.0,12.3 C 7.7,12.0 7.7,11.4 8.0,11.1 C 8.3,10.8 8.9,10.8 9.2,11.1 L 11.1,13.0 Z',
    ],
  },

  // 桌面悬浮歌词：极简圆角对话气泡（两根纯净歌词线）
  desktopLyrics: {
    duotonePaths: [],
    strokePaths: [
      'M 6.0,5.2 H 18.0 A 2.4,2.4 0 0 1 20.4,7.6 V 15.0 A 2.4,2.4 0 0 1 18.0,17.4 H 10.6 L 6.4,20.4 V 17.4 H 6.0 A 2.4,2.4 0 0 1 3.6,15.0 V 7.6 A 2.4,2.4 0 0 1 6.0,5.2 Z',
      'M 8.0,10.0 H 16.0',
      'M 8.0,13.2 H 13.2',
    ],
  },

  // 设置：极简六齿精工齿轮（参考图右上角同款利落风格）
  settings: {
    duotonePaths: [],
    strokePaths: [
      'M 12,8.8 A 3.2,3.2 0 1 0 12,15.2 A 3.2,3.2 0 1 0 12,8.8 Z',
      'M 19.4,15.0 A 1.65,1.65 0 0 0 19.7,16.8 L 19.8,16.9 A 2.0,2.0 0 0 1 16.9,19.8 L 16.8,19.7 A 1.65,1.65 0 0 0 15.0,19.4 A 1.65,1.65 0 0 0 14.0,20.9 V 21.1 A 2.0,2.0 0 0 1 10.0,21.1 V 21.0 A 1.65,1.65 0 0 0 8.9,19.5 A 1.65,1.65 0 0 0 7.1,19.8 L 7.0,19.9 A 2.0,2.0 0 0 1 4.1,17.0 L 4.2,16.9 A 1.65,1.65 0 0 0 4.5,15.1 A 1.65,1.65 0 0 0 3.0,14.1 H 2.9 A 2.0,2.0 0 0 1 2.9,10.1 H 3.0 A 1.65,1.65 0 0 0 4.5,9.0 A 1.65,1.65 0 0 0 4.2,7.2 L 4.1,7.1 A 2.0,2.0 0 0 1 7.0,4.2 L 7.1,4.3 A 1.65,1.65 0 0 0 8.9,4.6 H 9.0 A 1.65,1.65 0 0 0 10.0,3.1 V 2.9 A 2.0,2.0 0 0 1 14.0,2.9 V 3.0 A 1.65,1.65 0 0 0 15.0,4.5 A 1.65,1.65 0 0 0 16.8,4.2 L 16.9,4.1 A 2.0,2.0 0 0 1 19.8,7.0 L 19.7,7.1 A 1.65,1.65 0 0 0 19.4,8.9 V 9.0 A 1.65,1.65 0 0 0 20.9,10.0 H 21.1 A 2.0,2.0 0 0 1 21.1,14.0 H 21.0 A 1.65,1.65 0 0 0 19.4,15.0 Z',
    ],
  },

  // 切换浅色主题：纯净极简太阳（实心圆核 + 均匀八向短射线）
  themeLight: {
    duotonePaths: [],
    filledPaths: ['M 12,8.0 A 4.0,4.0 0 1 0 12,16.0 A 4.0,4.0 0 1 0 12,8.0 Z'],
    strokePaths: [
      'M 12,3.4 V 5.2',
      'M 12,18.8 V 20.6',
      'M 3.4,12 H 5.2',
      'M 18.8,12 H 20.6',
      'M 5.9,5.9 L 7.2,7.2',
      'M 16.8,16.8 L 18.1,18.1',
      'M 18.1,5.9 L 16.8,7.2',
      'M 7.2,16.8 L 5.9,18.1',
    ],
  },

  // 切换深色主题：纯净极简实心弯月（零杂乱红点与双层边）
  themeDark: {
    duotonePaths: [],
    strokePaths: [],
    filledPaths: [
      'M 19.2,14.6 A 7.4,7.4 0 1 1 9.4,4.8 A 6.0,6.0 0 0 0 19.2,14.6 Z',
    ],
  },
};

export const BUILTIN_PLATFORM_LOGO_IDS = ['netease', 'qqmusic', 'bilibili', 'kugou', 'itunes'] as const;
export type BuiltinPlatformLogoId = (typeof BUILTIN_PLATFORM_LOGO_IDS)[number];

/** 全平台统一的极简图标状态语义配色：默认克制中性墨色，选中态纯净高对比黑白。 */
export const CODA_ICON_STATE_COLORS = {
  dark: {
    inactive: '#989BA4',
    active: '#F6F7FA',
    inactiveDuotoneOpacity: 0,
    activeDuotoneOpacity: 0,
  },
  light: {
    inactive: '#5A5D66',
    active: '#141518',
    inactiveDuotoneOpacity: 0,
    activeDuotoneOpacity: 0,
  },
} as const;

export function hasBuiltinPlatformLogo(sourceId: string): sourceId is BuiltinPlatformLogoId {
  return (BUILTIN_PLATFORM_LOGO_IDS as readonly string[]).includes(sourceId.toLowerCase());
}
