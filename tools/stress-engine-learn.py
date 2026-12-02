"""引擎压力测试：复现 2026-12-02 的 use-after-free 崩溃条件。

背景：用户词库长期卡在 USER_MAX_CODES（4000 码），每次学新词都进 prune_user。
修复前的 bug：learn() 拿到 `UserWord& w` 后 prune 把它删了，随后 logf 里
`w.apps[app]` 往已释放内存插节点 → 堆写坏 → 下一次 map 插入崩在 _InsertNode。

这个脚本每轮学一个"新码+新词"（必然触发 prune），并穿插查询/联想，
跑几千轮后检查引擎是否还活着。修复前跑这脚本应该几十轮内崩；
修复后应该全绿且码数稳定在 4000。

用法：python stress-engine-learn.py [轮数]
"""
import random
import struct
import sys
import time

PIPE = r'\\.\pipe\inklink-engine'

import ctypes
from ctypes import wintypes

k32 = ctypes.WinDLL('kernel32', use_last_error=True)
# 句柄必须按 64 位声明：不设 restype 时 ctypes 默认 c_int，64 位句柄会被截断，
# 后续 WriteFile 全部失败（第一版压力脚本就栽在这，白排查了半天）
k32.CreateFileW.argtypes = [
    wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD, wintypes.LPVOID,
    wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE]
k32.CreateFileW.restype = wintypes.HANDLE
k32.WriteFile.argtypes = [
    wintypes.HANDLE, wintypes.LPCVOID, wintypes.DWORD,
    ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.ReadFile.argtypes = [
    wintypes.HANDLE, wintypes.LPVOID, wintypes.DWORD,
    ctypes.POINTER(wintypes.DWORD), wintypes.LPVOID]
k32.CloseHandle.argtypes = [wintypes.HANDLE]
GENERIC_READ = 0x80000000
GENERIC_WRITE = 0x40000000
OPEN_EXISTING = 3
INVALID_HANDLE_VALUE = ctypes.c_void_p(-1).value


def open_pipe(retries=20):
    for _ in range(retries):
        h = k32.CreateFileW(
            PIPE, GENERIC_READ | GENERIC_WRITE, 0, None, OPEN_EXISTING, 0, None)
        if h != INVALID_HANDLE_VALUE:
            return h
        time.sleep(0.2)
    raise SystemExit('连不上引擎管道')


def write_all(h, data: bytes):
    buf = ctypes.create_string_buffer(data, len(data))
    n = wintypes.DWORD()
    if not k32.WriteFile(h, buf, len(data), ctypes.byref(n), None):
        raise OSError(f'WriteFile 失败 (err={ctypes.get_last_error()})')
    if n.value != len(data):
        raise OSError('写不全')


def read_exact(h, n: int) -> bytes:
    out = b''
    buf = ctypes.create_string_buffer(n)
    while len(out) < n:
        got = wintypes.DWORD()
        if not k32.ReadFile(h, buf, n - len(out), ctypes.byref(got), None):
            raise OSError(f'ReadFile 失败 (err={ctypes.get_last_error()})')
        if got.value == 0:
            raise OSError('管道断开')
        out += buf.raw[:got.value]
    return out


def read_response(h):
    (count,) = struct.unpack('<I', read_exact(h, 4))
    items = []
    for _ in range(count):
        (ln,) = struct.unpack('<H', read_exact(h, 2))
        items.append(read_exact(h, ln).decode('utf-8', 'replace'))
    return items


def with_pipe(fn):
    """引擎 serve_client 处理一条消息就返回、关连接——每条请求都要新连接。"""
    h = open_pipe()
    try:
        return fn(h)
    finally:
        k32.CloseHandle(h)


def send_query(h, code):
    b = code.encode()
    write_all(h, struct.pack('<BI', 1, len(b)) + b)
    return read_response(h)


def query(code):
    return with_pipe(lambda h: send_query(h, code))


def send_select(h, index, code, word, app):
    cb = code.encode()
    wb = word.encode()
    ab = app.encode()
    write_all(h, struct.pack('<BI', 2, index) + struct.pack('<I', len(cb)) + cb
              + struct.pack('<H', len(wb)) + wb
              + struct.pack('<H', len(ab)) + ab)
    return read_response(h)


def send_hint(h, prev, cur):
    pb = prev.encode()
    cb = cur.encode()
    write_all(h, struct.pack('<B', 9) + struct.pack('<H', len(pb)) + pb
              + struct.pack('<H', len(cb)) + cb)
    return read_response(h)


def main():
    rounds = int(sys.argv[1]) if len(sys.argv) > 1 else 800
    rnd = random.Random(20261202)
    syllables = ['ba', 'bu', 'ha', 'he', 'ni', 'hao', 'shi', 'kan', 'zhong', 'guo',
                 'qing', 'tian', 'ming', 'yue', 'hua', 'kai']
    # 造新码：随机 4-6 音节，几乎肯定不在词库里（触发 learn 新码 → prune）
    def new_code():
        # 字典序越靠前越好：prune_user 老逻辑删的是"map 里第一个 total<=1 的码"，
        # 新码必须排到所有弱码前面，才会"刚学就被剪"→ 触发 use-after-free。
        # "aab" 前缀几乎能排到整本字典最前（字典里 a/ai/an 开头都有，aab 更早）。
        n = rnd.randint(2, 3)
        return 'aabaa' + ''.join(rnd.choice(syllables) for _ in range(n))

    ok = 0
    t0 = time.time()
    try:
        for i in range(rounds):
            code = new_code()
            with_pipe(lambda h: send_query(h, code[:8]))
            # 选词 → learn() → 新码 → prune_user（崩溃现场）
            with_pipe(lambda h: send_select(h, 0, code, '压力' + str(i % 97), 'stress'))
            # 联想 → learn_pair → prune_pairs
            if i % 3 == 0:
                with_pipe(lambda h: send_hint(h, '压力', '测试'))
            ok += 1
            if i and i % 200 == 0:
                print(f'  {i} 轮通过  ({time.time() - t0:.1f}s)')
    except OSError as e:
        print(f'!! 第 {ok} 轮后管道断开：{e}（引擎可能崩了）')
        return 1

    print(f'完成 {ok}/{rounds} 轮，引擎仍存活')


if __name__ == '__main__':
    sys.exit(main())
