import { useState } from "react";
import { api } from "../../shared/ipc";

const GROUPS: { name: string; emojis: string[] }[] = [
  {
    name: "表情",
    emojis: ["😀", "😂", "😄", "😅", "🤣", "😊", "😍", "😘", "😜", "🤔", "😎", "😭", "😤", "🥳", "😴", "🤗"],
  },
  {
    name: "手势",
    emojis: ["👍", "👎", "👏", "🙌", "👌", "✌️", "🤞", "👋", "💪", "🙏", "🖐️", "✍️", "🤙", "👊", "✋", "🤟"],
  },
  {
    name: "爱心",
    emojis: ["❤️", "🧡", "💛", "💚", "💙", "💜", "🖤", "💖", "💕", "💗", "💓", "💞", "🌹", "💘", "💝", "🫶"],
  },
  {
    name: "符号",
    emojis: ["⭐", "✨", "🔥", "🎉", "💯", "⚡", "🌈", "☀️", "🌙", "☁️", "❓", "❗", "💫", "🌀", "🔔", "💬"],
  },
  {
    name: "动物",
    emojis: ["🐶", "🐱", "🐰", "🦊", "🐻", "🐼", "🐨", "🦁", "🐯", "🐸", "🐵", "🦉", "🦋", "🐝", "🐢", "🐙"],
  },
  {
    name: "食物",
    emojis: ["🍎", "🍓", "🍉", "🍇", "🍑", "🍒", "🍍", "🥑", "🍔", "🍕", "🍜", "🍰", "☕", "🍵", "🥤", "🍺"],
  },
];

export default function EmojiPanel() {
  const [copied, setCopied] = useState<string>("");

  const pick = async (emoji: string) => {
    await api.copyText(emoji);
    setCopied(emoji);
    setTimeout(() => setCopied(""), 1200);
  };

  return (
    <div className="emoji-panel">
      {GROUPS.map((g) => (
        <div className="emoji-group" key={g.name}>
          <div className="emoji-group__name">{g.name}</div>
          <div className="emoji-grid">
            {g.emojis.map((e) => (
              <button
                key={e}
                className={`emoji-btn ${copied === e ? "copied" : ""}`}
                onClick={() => pick(e)}
              >
                {e}
              </button>
            ))}
          </div>
        </div>
      ))}
    </div>
  );
}
