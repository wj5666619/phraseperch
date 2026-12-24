import { useEffect, useState } from "react";
import { api } from "../../shared/ipc";
import type { StatsOverview } from "../../shared/types";
import { useLang, useT } from "../../shared/i18n";
import { formatRelative } from "../../shared/format";

/** 后端 content_type → 已有类型筛选文案的 key 片段。 */
const TYPE_KEY: Record<string, string> = {
  text: "text",
  link: "link",
  image: "image",
  file: "file",
  code: "code",
  otp: "otp",
  video: "video",
  rich_text: "richText",
};

function formatBytes(n: number): string {
  if (!n || n < 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  let v = n;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  return `${i === 0 || v >= 100 ? Math.round(v) : v.toFixed(1)} ${units[i]}`;
}

function mmdd(ts: number): string {
  const d = new Date(ts);
  return `${d.getMonth() + 1}/${d.getDate()}`;
}

interface Props {
  /** 点「类型 / 来源」行时把列表筛过去；不传则整块只读。 */
  onFilter?: (patch: { type?: string; app?: string }) => void;
}

/**
 * 洞察面板：把库里已有的事实（新增、使用次数、来源、类型）折成几眼能看完的图。
 * 数据由一次 `stats_overview` 取齐，条形图全用 CSS，不引图表库。
 * 类型与来源两栏可点：看到「chrome.exe 18 条」能直接跳过去看那 18 条。
 */
export default function InsightsPanel({ onFilter }: Props) {
  const t = useT();
  const lang = useLang();
  const [stats, setStats] = useState<StatsOverview | null>(null);
  const [error, setError] = useState(false);

  useEffect(() => {
    let alive = true;
    api
      .statsOverview(new Date().getTimezoneOffset())
      .then((s) => {
        if (alive) setStats(s);
      })
      .catch(() => {
        if (alive) setError(true);
      });
    return () => {
      alive = false;
    };
  }, []);

  if (error) return <div className="insights__hint">{t("insights.failed")}</div>;
  if (!stats) return <div className="insights__hint">{t("insights.loading")}</div>;
  if (!stats.total) return <div className="insights__hint">{t("insights.empty")}</div>;

  // 近 14 天补零：后端只返回有数据的日子，缺的那几天要显示成空柱
  const counts = new Map(stats.daily.map((d) => [Number(d.name), d.count]));
  const now = new Date();
  const todayStart = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const days = Array.from({ length: 14 }, (_, i) => {
    const ts = todayStart - (13 - i) * 86400000;
    return { ts, count: counts.get(ts) ?? 0 };
  });
  const maxDay = Math.max(1, ...days.map((d) => d.count));
  const maxType = Math.max(1, ...stats.types.map((x) => x.count));
  const maxApp = Math.max(1, ...stats.top_apps.map((x) => x.count));

  return (
    <div className="insights">
      <div className="insights__grid">
        <div className="insights__stat">
          <span>{t("insights.total")}</span>
          <strong>{stats.total}</strong>
        </div>
        <div className="insights__stat">
          <span>{t("insights.added7d")}</span>
          <strong>+{stats.added_7d}</strong>
        </div>
        <div className="insights__stat">
          <span>{t("insights.used")}</span>
          <strong>{stats.used_total}</strong>
        </div>
        <div className="insights__stat">
          <span>{t("insights.storage")}</span>
          <strong>{formatBytes(stats.storage_bytes)}</strong>
        </div>
      </div>

      <section className="insights__card">
        <div className="insights__title">{t("insights.daily")}</div>
        <div className="insights__chart">
          {days.map((d) => (
            <div className="insights__col" key={d.ts} title={`${mmdd(d.ts)} · ${d.count}`}>
              <div
                className="insights__bar"
                data-empty={d.count === 0 ? "true" : "false"}
                style={{ height: `${Math.max(4, (d.count / maxDay) * 100)}%` }}
              />
            </div>
          ))}
        </div>
        <div className="insights__axis">
          <span>{mmdd(days[0].ts)}</span>
          <span>{mmdd(days[days.length - 1].ts)}</span>
        </div>
      </section>

      <section className="insights__card">
        <div className="insights__title">{t("insights.types")}</div>
        {stats.types.map((x) => (
          <div
            className={"insights__row" + (onFilter ? " insights__row--clickable" : "")}
            key={x.name}
            role={onFilter ? "button" : undefined}
            tabIndex={onFilter ? 0 : undefined}
            onClick={onFilter ? () => onFilter({ type: x.name }) : undefined}
            onKeyDown={
              onFilter
                ? (e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      onFilter({ type: x.name });
                    }
                  }
                : undefined
            }
          >
            <span className="insights__row-name">
              {t(`filter.type.${TYPE_KEY[x.name] ?? "text"}`)}
            </span>
            <div className="insights__track">
              <div className="insights__fill" style={{ width: `${(x.count / maxType) * 100}%` }} />
            </div>
            <span className="insights__row-value">{x.count}</span>
          </div>
        ))}
      </section>

      {stats.top_apps.length > 0 && (
        <section className="insights__card">
          <div className="insights__title">{t("insights.apps")}</div>
          {stats.top_apps.map((x) => (
            <div
              className={"insights__row" + (onFilter ? " insights__row--clickable" : "")}
              key={x.name}
              role={onFilter ? "button" : undefined}
              tabIndex={onFilter ? 0 : undefined}
              onClick={onFilter ? () => onFilter({ app: x.name }) : undefined}
              onKeyDown={
                onFilter
                  ? (e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        onFilter({ app: x.name });
                      }
                    }
                  : undefined
              }
            >
              <span className="insights__row-name" title={x.name}>
                {x.name}
              </span>
              <div className="insights__track">
                <div
                  className="insights__fill insights__fill--alt"
                  style={{ width: `${(x.count / maxApp) * 100}%` }}
                />
              </div>
              <span className="insights__row-value">{x.count}</span>
            </div>
          ))}
        </section>
      )}

      {stats.top_entries.length > 0 && (
        <section className="insights__card">
          <div className="insights__title">{t("insights.top")}</div>
          <ol className="insights__list">
            {stats.top_entries.map((e, i) => (
              <li key={e.id}>
                <span className="insights__rank">{i + 1}</span>
                <span className="insights__entry" title={e.preview}>
                  {e.preview || "—"}
                </span>
                <span className="insights__count">{e.use_count}</span>
              </li>
            ))}
          </ol>
        </section>
      )}

      <div className="insights__foot">
        <span>
          {t("insights.pinned")} {stats.pinned}
        </span>
        <span>
          {t("insights.favorite")} {stats.favorite}
        </span>
        {stats.oldest_ts ? (
          <span>
            {t("insights.oldest")} {formatRelative(stats.oldest_ts, lang)}
          </span>
        ) : null}
      </div>
    </div>
  );
}
