import { lazy, Suspense } from "react";
import { X } from "lucide-react";
import TagManager from "../tags/TagManager";
import StickerManager from "../sticker/StickerManager";
import InsightsPanel from "../insights/InsightsPanel";
import type { ClipboardEntry } from "../../shared/types";
import { useT } from "../../shared/i18n";

// 设置面板体积较大，按需懒加载独立 chunk，抽屉打开时才拉取。
const SettingsPanel = lazy(() => import("../settings/SettingsPanel"));

export type DrawerPanel = "settings" | "tags" | "sticker" | "insights" | null;

interface Props {
  panel: DrawerPanel;
  entries: ClipboardEntry[];
  activeTag: string;
  onSelectTag: (tag: string) => void;
  onChanged: () => void;
  onClose: () => void;
  /** 洞察面板点类型 / 来源行：把列表筛过去并关闭抽屉。 */
  onInsightFilter?: (patch: { type?: string; app?: string }) => void;
}

const TITLE_KEYS: Record<Exclude<DrawerPanel, null>, string> = {
  settings: "drawer.settings",
  tags: "drawer.tags",
  sticker: "drawer.sticker",
  insights: "drawer.insights",
};

export default function Drawer({ panel, entries, activeTag, onSelectTag, onChanged, onClose, onInsightFilter }: Props) {
  const tr = useT();
  if (!panel) return null;
  return (
    <div className={`drawer${panel === "settings" ? " drawer--wide" : ""}`}>
      <div className="drawer__head">
        <strong>{tr(TITLE_KEYS[panel])}</strong>
        <button className="icon-btn" onClick={onClose}>
          <X size={17} />
        </button>
      </div>
      <div className="drawer__body">
        {panel === "settings" && (
          <Suspense fallback={null}>
            <SettingsPanel onChanged={onChanged} />
          </Suspense>
        )}
        {panel === "tags" && (
          <TagManager entries={entries} activeTag={activeTag} onSelectTag={onSelectTag} onChanged={onChanged} />
        )}
        {panel === "sticker" && <StickerManager />}
        {panel === "insights" && <InsightsPanel onFilter={onInsightFilter} />}
      </div>
    </div>
  );
}
