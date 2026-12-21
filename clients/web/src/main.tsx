// Coda-Omni Web 端入口：按职责加载模块化设计系统样式并挂载根组件。

import React from 'react';
import ReactDOM from 'react-dom/client';
import './styles/tokens.css';
import './styles/layout.css';
import './styles/controls.css';
import './styles/cards.css';
import './styles/surfaces.css';
import './styles/home.css';
import './styles/liquid-glass.css';
import './styles/floating-bar.css';
import './styles/player.css';
import './styles/player-controls.css';
import './styles/coverflow.css';
import { App } from './App';

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <App />
  </React.StrictMode>
);
