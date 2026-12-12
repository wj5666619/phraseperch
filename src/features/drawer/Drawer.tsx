import { X } from "lucide-react";
import SettingsPanel from "../settings/SettingsPanel";
import TagManager from "../tags/TagManager";
import EmojiPanel from "../emoji/EmojiPanel";
import StickerManager from "../sticker/StickerManager";
import type { ClipboardEntry } from "../../shared/types";
import { useT } from "../../shared/i18n";

export type DrawerPanel = "settings" | "tags" | "emoji" | "sticker" | null;

interface Props {
  panel: DrawerPanel;
  entries: ClipboardEntry[];
  activeTag: string;
  onSelectTag: (tag: string) => void;
  onChanged: () => void;
  onClose: () => void;
}

const TITLE_KEYS: Record<Exclude<DrawerPanel, null>, string> = {
  settings: "drawer.settings",
  tags: "drawer.tags",
  emoji: "drawer.emoji",
  sticker: "drawer.sticker",
};

export default function Drawer({ panel, entries, activeTag, onSelectTag, onChanged, onClose }: Props) {
  const tr = useT();
  if (!panel) return null;
  return (
    <div className="drawer">
      <div className="drawer__head">
        <strong>{tr(TITLE_KEYS[panel])}</strong>
        <button className="icon-btn" onClick={onClose}>
          <X size={17} />
        </button>
      </div>
      <div className="drawer__body">
        {panel === "settings" && <SettingsPanel onChanged={onChanged} />}
        {panel === "tags" && (
          <TagManager entries={entries} activeTag={activeTag} onSelectTag={onSelectTag} onChanged={onChanged} />
        )}
        {panel === "emoji" && <EmojiPanel />}
        {panel === "sticker" && <StickerManager />}
      </div>
    </div>
  );
}
