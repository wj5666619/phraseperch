import { api } from "./ipc";

/// 视频封面路径惰性缓存：key 为首个文件路径，value 为封面磁盘路径或 null（系统无预览）。
/// 列表虚拟化复用卡片、详情/小窗多次进入时，避免重复向后端 COM 抽帧命令发起请求。
const cache = new Map<string, string | null>();

/// 拉取视频封面；命中缓存直接返回，失败记 null 不重试。
export function getVideoThumb(path: string): Promise<string | null> {
  const hit = cache.get(path);
  if (hit !== undefined) return Promise.resolve(hit);
  return api
    .getVideoThumbnail(path)
    .then((src) => {
      cache.set(path, src);
      return src;
    })
    .catch(() => {
      cache.set(path, null);
      return null;
    });
}

/// 读取已缓存的封面路径（未拉取过返回 null），用于首帧同步渲染。
export function cachedVideoThumb(path: string): string | null {
  return cache.get(path) ?? null;
}
