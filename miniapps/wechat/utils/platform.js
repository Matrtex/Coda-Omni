// 跨小程序原生 API 统一适配层：兼容微信 (wx)、支付宝 (my) 与抖音 (tt)。

function detectRuntime() {
  if (typeof wx !== 'undefined' && wx && typeof wx.request === 'function') {
    return { name: 'wechat', api: wx };
  }
  if (typeof tt !== 'undefined' && tt && typeof tt.request === 'function') {
    return { name: 'douyin', api: tt };
  }
  if (typeof my !== 'undefined' && my && typeof my.request === 'function') {
    return { name: 'alipay', api: my };
  }
  return { name: 'unknown', api: null };
}

function getPlatformName() {
  return detectRuntime().name;
}

function getStorageSync(key, fallback) {
  const { name, api } = detectRuntime();
  if (!api) return fallback;
  try {
    if (name === 'alipay') {
      const res = api.getStorageSync({ key });
      return res && res.data !== undefined && res.data !== null ? res.data : fallback;
    }
    const val = api.getStorageSync(key);
    return val !== '' && val !== undefined && val !== null ? val : fallback;
  } catch (_err) {
    return fallback;
  }
}

function setStorageSync(key, value) {
  const { name, api } = detectRuntime();
  if (!api) return;
  try {
    if (name === 'alipay') {
      api.setStorageSync({ key, data: value });
      return;
    }
    api.setStorageSync(key, value);
  } catch (_err) {
    // 忽略沙盒存储写入失败
  }
}

function requestJson(options) {
  const { name, api } = detectRuntime();
  return new Promise((resolve, reject) => {
    if (!api) {
      reject(new Error('当前环境不支持原生网络请求'));
      return;
    }
    const reqOpts = {
      url: options.url,
      method: options.method || 'GET',
      data: options.data,
      timeout: options.timeout || 12000,
      success(res) {
        const statusCode = res.statusCode || res.status || 200;
        if (statusCode >= 200 && statusCode < 300) {
          resolve(res.data);
        } else {
          const msg = (res.data && res.data.error) || ('HTTP ' + statusCode);
          reject(new Error(msg));
        }
      },
      fail(err) {
        reject(new Error((err && (err.errMsg || err.errorMessage)) || '网络请求失败'));
      }
    };
    if (name === 'alipay') {
      reqOpts.headers = options.header || { 'Content-Type': 'application/json' };
    } else {
      reqOpts.header = options.header || { 'Content-Type': 'application/json' };
    }
    api.request(reqOpts);
  });
}

function showToast(title) {
  const { name, api } = detectRuntime();
  if (!api) return;
  if (name === 'alipay') {
    api.showToast({ content: title, duration: 1800 });
    return;
  }
  api.showToast({ title, icon: 'none', duration: 1800 });
}

function showConfirm(title, content) {
  const { name, api } = detectRuntime();
  return new Promise((resolve) => {
    if (!api) {
      resolve(true);
      return;
    }
    if (name === 'alipay' && typeof api.confirm === 'function') {
      api.confirm({
        title,
        content,
        confirmButtonText: '同意并下载',
        cancelButtonText: '取消',
        success(res) { resolve(Boolean(res && res.confirm)); },
        fail() { resolve(false); }
      });
      return;
    }
    if (typeof api.showModal === 'function') {
      api.showModal({
        title,
        content,
        confirmText: '同意并下载',
        cancelText: '取消',
        success(res) { resolve(Boolean(res && res.confirm)); },
        fail() { resolve(false); }
      });
      return;
    }
    resolve(true);
  });
}

function switchTab(url) {
  const { api } = detectRuntime();
  if (!api || typeof api.switchTab !== 'function') return;
  api.switchTab({ url });
}

function createAudioDriver() {
  const { api } = detectRuntime();
  if (!api) return null;
  if (typeof api.getBackgroundAudioManager === 'function') {
    return api.getBackgroundAudioManager();
  }
  if (typeof api.createInnerAudioContext === 'function') {
    return api.createInnerAudioContext();
  }
  return null;
}

module.exports = {
  getPlatformName,
  getStorageSync,
  setStorageSync,
  requestJson,
  showToast,
  showConfirm,
  switchTab,
  createAudioDriver
};
