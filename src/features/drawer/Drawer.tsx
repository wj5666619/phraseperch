import { X } from "lucide-react";
import SettingsPanel from "../settings/SettingsPanel";
import TagManager from "../tags/TagManager";
import EmojiPanel from "../emoji/EmojiPanel";
import type { ClipboardEntry } from "../../shared/types";

export type DrawerPanel = "settings" | "tags" | "emoji" | null;

interface Props {
  panel: DrawerPanel;
  entries: ClipboardEntry[];
  activeTag: string;
  onSelectTag: (tag: string) => void;
  onChanged: () => void;
  onClose: () => void;
}

const TITLES: Record<Exclude<DrawerPanel, null>, string> = {
  settings: "设置",
  tags: "标签管理",
  emoji: "表情库",
};

export default function Drawer({ panel, entries, activeTag, onSelectTag, onChanged, onClose }: Props) {
  if (!panel) return null;
  return (
    <div className="drawer">
      <div className="drawer__head">
        <strong>{TITLES[panel]}</strong>
        <button className="icon-btn" onClick={onClose}>
          <X size={17} />
        </button>
      </div>
      <div className="drawer__body">
        {panel === "settings" && <SettingsPanel />}
        {panel === "tags" && (
          <TagManager entries={entries} activeTag={activeTag} onSelectTag={onSelectTag} onChanged={onChanged} />
        )}
        {panel === "emoji" && <EmojiPanel />}
      </div>
    </div>
  );
}
