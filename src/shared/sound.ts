/// 轻量提示音：优先 WebAudio 合成短嘀声；WebAudio 不可用或被自动播放
/// 策略挂起时，回退后端系统蜂鸣（Rust MessageBeep），保证真机一定有反馈。
import { api } from "./ipc";

let ctx: AudioContext | null = null;
let warmed = false;

function fallbackBeep(): void {
  api.playBeep().catch(() => undefined);
}

function getCtor(): typeof AudioContext | null {
  return (
    window.AudioContext ??
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext ??
    null
  );
}

function ensureCtx(): AudioContext | null {
  if (ctx) return ctx;
  const Ctor = getCtor();
  if (!Ctor) return null;
  ctx = new Ctor();
  return ctx;
}

/// 预热：在用户手势（pointerdown/keydown）内同步创建并恢复上下文，
/// 避免后续异步回调里 AudioContext 被自动播放策略挂起。
export function warmUpAudio(): void {
  const ctxLocal = ensureCtx();
  if (!ctxLocal) return;
  if (ctxLocal.state === "suspended") {
    void ctxLocal.resume().catch(() => undefined);
  }
}

/// 绑一次性手势预热监听；重复调用安全。
export function bindAudioWarmup(): void {
  if (warmed) return;
  const handler = () => warmUpAudio();
  window.addEventListener("pointerdown", handler, { once: true, passive: true });
  window.addEventListener("keydown", handler, { once: true, passive: true });
  warmed = true;
}

/// 播放一次成功提示音；enabled 为 false 时静默，volume 为 0.0–1.0。
/// freq 区分复制/粘贴音色：复制偏高（880Hz），粘贴偏低（620Hz）。
/// 先等待 AudioContext 解除 suspended 再排振荡器，避免 WebView2 首声被吞。
export function playTick(enabled: boolean, volume = 0.12, freq = 880) {
  if (!enabled) return;
  const v = Math.min(1, Math.max(0, volume));
  try {
    if (!getCtor()) {
      fallbackBeep();
      return;
    }
    const ctxLocal = ensureCtx();
    if (!ctxLocal) {
      fallbackBeep();
      return;
    }
    // 面板已隐藏：WebAudio 会被挂起，直接走后端系统蜂鸣兜底，避免静默。
    const hidden = typeof document !== "undefined" && document.hidden;
    if (hidden) {
      fallbackBeep();
      return;
    }
    if (ctxLocal.state === "suspended") {
      void ctxLocal
        .resume()
        .then(() => {
          if (ctxLocal.state === "running") scheduleTick(ctxLocal, v, freq);
          else fallbackBeep();
        })
        .catch(() => fallbackBeep());
    } else {
      scheduleTick(ctxLocal, v, freq);
    }
  } catch {
    fallbackBeep();
  }
}

function scheduleTick(audio: AudioContext, v: number, freq: number) {
  const osc = audio.createOscillator();
  const gain = audio.createGain();
  osc.type = "sine";
  osc.frequency.value = freq;
  const now = audio.currentTime;
  gain.gain.setValueAtTime(0.0001, now);
  gain.gain.exponentialRampToValueAtTime(v, now + 0.012);
  gain.gain.exponentialRampToValueAtTime(0.0001, now + 0.12);
  osc.connect(gain);
  gain.connect(audio.destination);
  osc.start(now);
  osc.stop(now + 0.13);
}
