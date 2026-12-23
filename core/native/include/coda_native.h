// 跨端原生库的 C 接口，字符串均为不含结束符的 UTF-8 字节序列。

#ifndef CODA_NATIVE_H
#define CODA_NATIVE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

uint32_t coda_native_abi(void);

// 文本仅在回调内有效，返回零可中止解析。解析整体成功时返回一。
typedef int32_t (*CodaEmitLine)(uint64_t start_ms, uint64_t end_ms, const uint8_t *text, size_t length);
int32_t coda_parse_lrc(const uint8_t *data, size_t length, CodaEmitLine emit);

#ifndef CODA_LYRICS_ONLY
typedef struct CodaPlayer CodaPlayer;
enum CodaPlaybackState {
    CODA_OPENING = 0,
    CODA_READY = 1,
    CODA_ENDED = 2,
    CODA_FAILED = 3
};
typedef struct CodaSnapshot {
    uint64_t position_ms;
    uint64_t duration_ms;
    uint32_t state;
} CodaSnapshot;

// 异步打开本地绝对路径或本机票据地址，音量范围为零到一。返回空指针时不再访问该会话。
CodaPlayer *coda_audio_open(const uint8_t *data, size_t length, float volume);
CodaSnapshot coda_audio_status(const CodaPlayer *player);
void coda_audio_volume(const CodaPlayer *player, float volume);
void coda_audio_pause(const CodaPlayer *player, int32_t paused);
void coda_audio_seek(const CodaPlayer *player, uint64_t ms);

// 所有调用都结束后由所有者释放一次，含异步打开失败的非空句柄。
void coda_audio_close(CodaPlayer *player);
#endif

#ifdef __cplusplus
}
#endif

#endif
