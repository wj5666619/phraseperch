/// 轻量提示音：WebAudio 合成短嘀声，无需音频资源。

let ctx: AudioContext | null = null;

/// 播放一次成功提示音；enabled 为 false 时静默，volume 为 0.0–1.0。
/// 先等待 AudioContext 解除 suspended 再排振荡器，避免 WebView2 首声被吞。
export function playTick(enabled: boolean, volume = 0.12) {
  if (!enabled) return;
  const v = Math.min(1, Math.max(0, volume));
  try {
    if (!ctx) {
      const Ctor =
        window.AudioContext ??
        (window as unknown as { webkitAudioContext?: typeof AudioContext })
          .webkitAudioContext;
      if (!Ctor) return;
      ctx = new Ctor();
    }
    const ctxLocal = ctx;
    if (ctxLocal.state === "suspended") {
      void ctxLocal
        .resume()
        .then(() => scheduleTick(ctxLocal, v))
        .catch(() => undefined);
    } else {
      scheduleTick(ctxLocal, v);
    }
  } catch {
    /* 音频不可用时静默 */
  }
}

function scheduleTick(audio: AudioContext, v: number) {
  const osc = audio.createOscillator();
  const gain = audio.createGain();
  osc.type = "sine";
  osc.frequency.value = 880;
  const now = audio.currentTime;
  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.exponentialRampToValueAtTime(v, now + 0.012);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.12);
  osc.connect(gain);
  gain.connect(audio.destination);
  osc.start(now);
  osc.stop(now + 0.13);
}
