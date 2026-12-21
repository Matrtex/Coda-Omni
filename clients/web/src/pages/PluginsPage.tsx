// 平台与账号管理页：展示已接入平台账号、云端热更平台目录及折叠式高级扩展导入抽屉。

import React, { useState } from 'react';
import { ChevronDown, ChevronUp, RefreshCw, Terminal } from 'lucide-react';
import { useApp } from '../state/AppContext';
import { GlassButton } from '../components/common/LiquidGlassUI';
import { AdvancedExtensionsPanel } from '../components/plugins/AdvancedExtensionsPanel';
import { CloudCatalogSection } from '../components/plugins/CloudCatalogSection';
import { PlatformAccountsSection } from '../components/plugins/PlatformAccountsSection';

export const PluginsPage: React.FC = () => {
  const { refreshBridgeState } = useApp();
  const [showAdvanced, setShowAdvanced] = useState(false);
  const [showLogs, setShowLogs] = useState(false);

  return (
    <div className="page-container">
      <div className="page-header">
        <div>
          <h1 className="page-title">平台与账号</h1>
          <p className="page-subtitle">
            选择你想听的音乐平台即可免登录听访客音源，登录账号可同步个人歌单与无损音质
          </p>
        </div>

        <div style={{ display: 'flex', gap: 10 }}>
          <GlassButton size="sm" icon={<RefreshCw size={14} />} iconPosition="start" onClick={() => void refreshBridgeState()}>
            刷新状态
          </GlassButton>
        </div>
      </div>

      <PlatformAccountsSection />
      <CloudCatalogSection />

      <div className="section-block" style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
        <GlassButton
          size="sm"
          icon={showAdvanced ? <ChevronUp size={14} /> : <ChevronDown size={14} />}
          iconPosition="end"
          onClick={() => setShowAdvanced((v) => !v)}
        >
          高级扩展与手动导入（本地插件包 / 洛雪脚本 / 运行日志）
        </GlassButton>
        {showAdvanced && (
          <GlassButton size="sm" icon={<Terminal size={14} />} iconPosition="start" onClick={() => setShowLogs((v) => !v)}>
            {showLogs ? '隐藏日志' : '运行日志'}
          </GlassButton>
        )}
      </div>

      {showAdvanced && <AdvancedExtensionsPanel showLogs={showLogs} />}
    </div>
  );
};
