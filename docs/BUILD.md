# 构建与验证指南

## 环境要求（Phase 1：Core / Bridge / Web）
- `Node.js >= 20.0.0`（推荐 22 LTS）
- `Python >= 3.10`（用于运行仓库静态门禁 `tools/check_repo.py`）

## 本地开发与联调

```bash
# 安装工作区依赖
npm install

# 一键启动本地插件桥接服务（http://127.0.0.1:4318）与 Web 端（http://127.0.0.1:5173）
npm run dev
```

## 全量检查与生产构建

```bash
# 运行完整门禁（静态规范检查 + TypeScript 类型检查 + 单元测试 + 生产构建）
npm run check
```

分别运行各项任务：

```bash
python tools/check_repo.py   # 目录边界、600 行体积红线、LF/UTF-8、中文文件头与版本一致性检查
npm run typecheck            # core / server/bridge / clients/web 类型检查
npm test                     # core 单元测试 + bridge 插件沙盒全链路集成测试
npm run build                # 构建全部工作区生产产物
```
