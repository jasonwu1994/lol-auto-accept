import React, {useEffect, useMemo, useRef, useState} from 'react';
import {flushSync} from 'react-dom';
import {getCurrentWindow} from '@tauri-apps/api/window';
import {augmentApi} from './api';
import {useSyncAppTheme} from './useSyncAppTheme';
import type {
  AugmentServiceStatus,
  GuideAugmentRow,
  HeroGuidePayload,
  HeroIndexSummary,
  LocalizedSpecialPlay,
} from './types';
import './augment-ocr.css';

type RarityFilter = 'all' | 'prismatic' | 'gold' | 'silver';
type SortMetric = 'winRate' | 'pickRate';
type PickerTab = 'all' | 'ally' | 'enemy';

interface PendingHeroInfo {
  slug: string;
  name: string;
  iconUrl?: string;
}

const OPACITY_STORAGE_KEY = 'lol-augment-guide-opacity';

const HERO_TIER_ORDER: Record<string, number> = {
  'S+': 0,
  S: 1,
  'A+': 2,
  A: 3,
  'B+': 4,
  B: 5,
  'C+': 6,
  C: 7,
  'D+': 8,
  D: 9,
};

function heroTierRank(tier: string): number {
  return HERO_TIER_ORDER[tier.trim().toUpperCase()] ?? 99;
}

function compareHeroesByTierAndWinRate(a: HeroIndexSummary, b: HeroIndexSummary): number {
  return (
    heroTierRank(a.tier) - heroTierRank(b.tier) ||
    b.winRate - a.winRate ||
    a.rank - b.rank
  );
}

function readSavedOpacity(): number {
  try {
    const raw = localStorage.getItem(OPACITY_STORAGE_KEY);
    if (raw) {
      const parsed = Number.parseFloat(raw);
      if (!Number.isNaN(parsed)) return Math.min(1, Math.max(0.25, parsed));
    }
  } catch {
    // ignore storage errors
  }
  return 0.85;
}

function rarityLabel(rarity: string): string {
  switch (rarity) {
    case 'prismatic':
      return '稜鏡';
    case 'gold':
      return '金色';
    case 'silver':
      return '銀色';
    default:
      return '';
  }
}

function fmtPct(v: number): string {
  return `${(v * 100).toFixed(1)}%`;
}

function fmtSamples(n: number): string {
  if (n >= 10000) return `${(n / 10000).toFixed(1)}萬`;
  return n.toLocaleString();
}

function parseSkillOrderSlots(order: string): string[] {
  return order
    .split(/[>,\s/]+/)
    .map(s => s.trim().toUpperCase())
    .filter(s => ['Q', 'W', 'E', 'R'].includes(s));
}

function matchHeroKey(hero: HeroIndexSummary, key: string): boolean {
  const k = key.trim().toLowerCase();
  if (!k) return false;
  return (
    String(hero.id) === k ||
    hero.slug.toLowerCase() === k ||
    hero.riotId.toLowerCase() === k ||
    hero.zhTwName.toLowerCase() === k ||
    hero.cnName.toLowerCase() === k
  );
}

export default function AugmentGuidePanel() {
  const [status, setStatus] = useState<AugmentServiceStatus | null>(null);
  const [guide, setGuide] = useState<HeroGuidePayload | null>(null);
  const [heroes, setHeroes] = useState<HeroIndexSummary[]>([]);
  const [pickerOpen, setPickerOpen] = useState(false);
  const [pickerTab, setPickerTab] = useState<PickerTab>('all');
  const [heroQuery, setHeroQuery] = useState('');
  const [activeTab, setActiveTab] = useState<string>('');
  const [activeSpecialId, setActiveSpecialId] = useState<string>('');
  const [rarityFilter, setRarityFilter] = useState<RarityFilter>('all');
  const [sortBy, setSortBy] = useState<SortMetric>('winRate');
  const [tipsExpanded, setTipsExpanded] = useState(false);
  const [opacity, setOpacity] = useState<number>(readSavedOpacity);
  const [loading, setLoading] = useState(true);
  const [pendingHero, setPendingHero] = useState<PendingHeroInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const pickerInputRef = useRef<HTMLInputElement | null>(null);
  const guideRef = useRef<HeroGuidePayload | null>(null);
  const heroesRef = useRef<HeroIndexSummary[]>([]);

  guideRef.current = guide;
  heroesRef.current = heroes;

  const dragStateRef = useRef<{
    pointerId: number;
    startX: number;
    startY: number;
    dragged: boolean;
    timer: ReturnType<typeof setTimeout> | null;
  } | null>(null);

  const activeChampion = status?.manualChampion || status?.detectedChampion || null;
  // Set while a collapse/expand request is in flight, so the content switches before the
  // backend resizes the window instead of after the status round-trip.
  const [collapsedOverride, setCollapsedOverride] = useState<boolean | null>(null);
  const collapsed = collapsedOverride ?? status?.guideCollapsed ?? false;

  useSyncAppTheme(status);

  useEffect(() => {
    document.documentElement.classList.add('augment-overlay-mode');
    const blockContextMenu = (e: MouseEvent) => e.preventDefault();
    window.addEventListener('contextmenu', blockContextMenu, true);
    let disposed = false;
    let stopStatus = () => {};

    // Fetch status and hero list independently so UI controls (collapse, opacity)
    // become interactive immediately without waiting for network-bound hero data.
    augmentApi
      .getStatus()
      .then(st => {
        if (disposed) return;
        setStatus(st);
        if (typeof st.guideOpacity === 'number' && !Number.isNaN(st.guideOpacity)) {
          setOpacity(st.guideOpacity);
        }
      })
      .catch(err => {
        if (!disposed) setError(err?.message ?? String(err));
      });

    augmentApi
      .listHeroes()
      .then(list => {
        if (!disposed) setHeroes(list);
      })
      .catch(() => {});

    augmentApi
      .listenStatus(st => {
        if (!disposed) {
          setStatus(st);
          if (typeof st.guideOpacity === 'number' && !Number.isNaN(st.guideOpacity)) {
            setOpacity(st.guideOpacity);
          }
        }
      })
      .then(stop => (disposed ? stop() : (stopStatus = stop)))
      .catch(() => {});

    return () => {
      disposed = true;
      stopStatus();
      window.removeEventListener('contextmenu', blockContextMenu, true);
      document.documentElement.classList.remove('augment-overlay-mode');
    };
  }, []);

  useEffect(() => {
    if (pickerOpen) {
      const id = requestAnimationFrame(() => pickerInputRef.current?.focus());
      return () => cancelAnimationFrame(id);
    }
    return undefined;
  }, [pickerOpen]);

  useEffect(() => {
    // Skip redundant reloads when transitioning from Champ Select numeric ID (e.g. "84")
    // to In-Game riotId (e.g. "Akali") for the exact same already-loaded champion.
    if (
      activeChampion &&
      guideRef.current &&
      matchHeroKey(guideRef.current.hero, activeChampion)
    ) {
      setPendingHero(null);
      setLoading(false);
      return undefined;
    }

    let disposed = false;
    if (activeChampion) {
      const target = heroesRef.current.find(h => matchHeroKey(h, activeChampion));
      if (target) {
        setPendingHero({
          slug: target.slug,
          name: target.zhTwName,
          iconUrl: target.iconUrl,
        });
      }
    }
    setLoading(true);
    setError(null);
    augmentApi
      .getHeroGuide(activeChampion)
      .then(data => {
        if (disposed) return;
        setGuide(data);
        setTipsExpanded(false);
        setActiveTab(prev => {
          if (prev === '__special__' && data.specialPlays.length > 0) return prev;
          if (data.builds.some(b => b.key === data.selectedBuildKey)) return data.selectedBuildKey;
          return data.defaultBuildKey || data.builds[0]?.key || '';
        });
        setActiveSpecialId(data.specialPlays[0]?.id ?? '');
      })
      .catch(err => {
        if (!disposed) setError(err?.message ?? String(err));
      })
      .finally(() => {
        if (!disposed) {
          setLoading(false);
          setPendingHero(null);
        }
      });
    return () => {
      disposed = true;
    };
  }, [activeChampion]);

  const currentBuild = useMemo(() => {
    if (!guide) return null;
    return guide.builds.find(b => b.key === activeTab) ?? guide.builds[0] ?? null;
  }, [guide, activeTab]);

  const activeSpecialPlay: LocalizedSpecialPlay | null = useMemo(() => {
    if (!guide || guide.specialPlays.length === 0) return null;
    return (
      guide.specialPlays.find(sp => sp.id === activeSpecialId) ?? guide.specialPlays[0] ?? null
    );
  }, [guide, activeSpecialId]);

  const activeSkillOrder = useMemo(() => {
    if (activeTab === '__special__' && activeSpecialPlay?.skillOrder) {
      return activeSpecialPlay.skillOrder;
    }
    return currentBuild?.skillOrder || guide?.skillOrder || '';
  }, [activeTab, activeSpecialPlay, currentBuild, guide]);

  const activeSkillCaps = useMemo(() => {
    if (activeTab === '__special__' && activeSpecialPlay?.skillLevelCaps) {
      return activeSpecialPlay.skillLevelCaps;
    }
    return {} as Record<string, number>;
  }, [activeTab, activeSpecialPlay]);

  const visibleAugments = useMemo(() => {
    if (!guide) return [];
    const source: GuideAugmentRow[] = currentBuild?.augments?.length
      ? currentBuild.augments
      : guide.overallAugments;
    const filtered =
      rarityFilter === 'all' ? source : source.filter(row => row.rarity === rarityFilter);

    // One-way descending sort: always high -> low by either winRate or pickRate.
    return [...filtered].sort((a, b) =>
      sortBy === 'pickRate'
        ? b.pickRate - a.pickRate || b.winRate - a.winRate
        : b.winRate - a.winRate || b.pickRate - a.pickRate,
    );
  }, [guide, currentBuild, rarityFilter, sortBy]);

  const pickerHeroes = useMemo(() => {
    const q = heroQuery.trim().toLowerCase();
    const matchesSearch = (h: HeroIndexSummary) =>
      !q ||
      h.zhTwName.toLowerCase().includes(q) ||
      h.cnName.toLowerCase().includes(q) ||
      h.slug.toLowerCase().includes(q) ||
      h.riotId.toLowerCase().includes(q);

    const resolveList = (keys: string[] | undefined): HeroIndexSummary[] => {
      if (!keys?.length) return [];
      const out: HeroIndexSummary[] = [];
      const seen = new Set<string>();
      for (const key of keys) {
        const found = heroes.find(h => matchHeroKey(h, key));
        if (found && !seen.has(found.slug)) {
          seen.add(found.slug);
          out.push(found);
        }
      }
      return out;
    };

    const allSorted = [...heroes].sort(compareHeroesByTierAndWinRate);
    const allAllies = resolveList(status?.liveAllyChampions);
    const allEnemies = resolveList(status?.liveEnemyChampions);

    return {
      all: allSorted.filter(matchesSearch),
      allies: allAllies.filter(matchesSearch),
      enemies: allEnemies.filter(matchesSearch),
      totalAll: allSorted.length,
      totalAllies: allAllies.length,
      totalEnemies: allEnemies.length,
    };
  }, [heroes, heroQuery, status?.liveAllyChampions, status?.liveEnemyChampions]);

  const detectedHero = useMemo(() => {
    const key = status?.detectedChampion;
    if (!key) return null;
    return heroes.find(h => matchHeroKey(h, key)) ?? null;
  }, [heroes, status?.detectedChampion]);

  const activePickerList = useMemo(() => {
    if (pickerTab === 'ally') return pickerHeroes.allies;
    if (pickerTab === 'enemy') return pickerHeroes.enemies;
    return pickerHeroes.all;
  }, [pickerTab, pickerHeroes]);

  const handleToggleCollapse = (nextCollapsed: boolean) => {
    // Commit the new layout first: otherwise the collapsed avatar (sized to the window) is
    // stretched across the expanded window until the new status arrives.
    flushSync(() => setCollapsedOverride(nextCollapsed));
    augmentApi
      .setGuideWindow(true, nextCollapsed)
      .then(st => setStatus(st))
      .catch(() => {})
      .finally(() => setCollapsedOverride(null));
  };

  const handleOpacityChange = (nextOpacity: number) => {
    const clamped = Math.min(1, Math.max(0.25, nextOpacity));
    setOpacity(clamped);
    try {
      localStorage.setItem(OPACITY_STORAGE_KEY, String(clamped));
    } catch {
      // ignore storage errors
    }
    augmentApi
      .setGuideOpacity(clamped)
      .then(st => setStatus(st))
      .catch(() => {});
  };

  const handleSelectBuild = (buildKey: string) => {
    setActiveTab(buildKey);
    if (buildKey !== '__special__') {
      augmentApi
        .setSelectedBuild(buildKey)
        .then(st => setStatus(st))
        .catch(() => {});
    }
  };

  const handlePickHero = (hero: HeroIndexSummary | null) => {
    setPickerOpen(false);
    setHeroQuery('');

    const nextActive = hero ? hero.slug : status?.detectedChampion || null;
    const isSameActive =
      (nextActive ?? '').toLowerCase() === (activeChampion ?? '').toLowerCase();

    if (!isSameActive) {
      const targetHero =
        hero ?? (nextActive ? heroes.find(h => matchHeroKey(h, nextActive)) ?? null : null);
      setPendingHero({
        slug: targetHero?.slug ?? nextActive ?? '',
        name: targetHero?.zhTwName ?? (nextActive || '對局英雄'),
        iconUrl: targetHero?.iconUrl,
      });
      setLoading(true);
      setError(null);
    }

    augmentApi
      .setChampion(hero ? hero.slug : null)
      .then(st => setStatus(st))
      .catch(err => {
        setPendingHero(null);
        setLoading(false);
        setError(err?.message ?? String(err));
      });
  };

  const beginNativeDrag = () => {
    getCurrentWindow()
      .startDragging()
      .catch(() => {});
  };

  const handleCollapsedPointerDown = (e: React.PointerEvent<HTMLButtonElement>) => {
    if (e.button !== 0) return;
    const timer = setTimeout(() => {
      if (dragStateRef.current) {
        dragStateRef.current.dragged = true;
        dragStateRef.current.timer = null;
        beginNativeDrag();
      }
    }, 220);
    dragStateRef.current = {
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      dragged: false,
      timer,
    };
  };

  const handleCollapsedPointerMove = (e: React.PointerEvent<HTMLButtonElement>) => {
    const state = dragStateRef.current;
    if (!state || state.dragged || state.pointerId !== e.pointerId) return;
    const dist = Math.hypot(e.clientX - state.startX, e.clientY - state.startY);
    if (dist > 5) {
      if (state.timer) clearTimeout(state.timer);
      state.timer = null;
      state.dragged = true;
      beginNativeDrag();
    }
  };

  const handleCollapsedPointerUp = (e: React.PointerEvent<HTMLButtonElement>) => {
    const state = dragStateRef.current;
    if (!state || state.pointerId !== e.pointerId) return;
    if (state.timer) clearTimeout(state.timer);
    const wasDragged = state.dragged;
    dragStateRef.current = null;
    if (!wasDragged) {
      handleToggleCollapse(false);
    }
  };

  const handleCollapsedPointerCancel = () => {
    if (dragStateRef.current?.timer) clearTimeout(dragStateRef.current.timer);
    dragStateRef.current = null;
  };

  // Global unified opacity applied to the entire floating element (both collapsed & expanded).
  const rootOpacityStyle = {opacity};

  const collapsedIconUrl = pendingHero?.iconUrl || guide?.hero.iconUrl;
  const collapsedIconAlt = pendingHero?.name || guide?.hero.zhTwName || '海克斯攻略';

  if (collapsed) {
    return (
      <button
        type="button"
        className="guide-collapsed-icon-btn"
        style={rootOpacityStyle}
        onPointerDown={handleCollapsedPointerDown}
        onPointerMove={handleCollapsedPointerMove}
        onPointerUp={handleCollapsedPointerUp}
        onPointerCancel={handleCollapsedPointerCancel}
      >
        {collapsedIconUrl ? (
          <img
            className="guide-collapsed-avatar"
            src={collapsedIconUrl}
            alt={collapsedIconAlt}
            draggable={false}
          />
        ) : (
          <span className="guide-collapsed-fallback">海</span>
        )}
      </button>
    );
  }

  const isHeroLoading = loading || Boolean(pendingHero);
  const headerHeroName = pendingHero?.name || guide?.hero.zhTwName;
  const skillSlots = parseSkillOrderSlots(activeSkillOrder);
  const displayedTips = guide
    ? tipsExpanded
      ? guide.heroTips
      : guide.heroTips.slice(0, 1)
    : [];

  const handleHeroQueryChange = (val: string) => {
    setHeroQuery(val);
    if (
      val.trim().length > 0 &&
      ((pickerTab === 'ally' && pickerHeroes.totalAllies === 0) ||
        (pickerTab === 'enemy' && pickerHeroes.totalEnemies === 0))
    ) {
      setPickerTab('all');
    }
  };

  return (
    <div className="guide-drawer" style={rootOpacityStyle}>
      <header className="guide-topbar">
        <button
          type="button"
          className={`guide-hero-switch-btn${pickerOpen ? ' is-open' : ''}`}
          title={pickerOpen ? '收合英雄選單' : '展開切換英雄攻略'}
          aria-expanded={pickerOpen}
          onClick={() => setPickerOpen(v => !v)}
        >
          <span className="guide-hero-switch-chevron" aria-hidden="true">
            ▾
          </span>
          <span className="guide-hero-switch-label">{pickerOpen ? '收合' : '英雄'}</span>
        </button>

        <div
          className="guide-topbar-title is-draggable"
          onPointerDown={e => {
            if (e.button === 0) beginNativeDrag();
          }}
          title="按住拖動視窗位置"
        >
          {headerHeroName ? `${headerHeroName} 攻略` : '海克斯攻略'}
        </div>

        <div
          className="guide-opacity-control"
          onPointerDown={e => e.stopPropagation()}
          title={`整體透明度 ${Math.round(opacity * 100)}%（縮小與展開共用）`}
        >
          <input
            type="range"
            className="guide-opacity-slider"
            min={0.25}
            max={1}
            step={0.05}
            value={opacity}
            aria-label="調整整體透明度"
            onChange={e => handleOpacityChange(Number.parseFloat(e.target.value))}
          />
          <span className="guide-opacity-val">{Math.round(opacity * 100)}%</span>
        </div>

        <button
          type="button"
          className="guide-icon-btn"
          title="縮小為懸浮小圖示（若要完全關閉請至主程式設定）"
          onClick={() => handleToggleCollapse(true)}
        >
          ✕
        </button>
      </header>

      <div className="guide-accent-line" />

      <div
        className={`guide-hero-picker-wrap${pickerOpen ? ' is-open' : ''}`}
        aria-hidden={!pickerOpen}
      >
        <div className="guide-hero-picker-inner">
          <div className="guide-hero-picker">
            <input
              ref={pickerInputRef}
              className="guide-picker-input"
              placeholder="搜尋全部英雄(繁/簡/英文)"
              value={heroQuery}
              tabIndex={pickerOpen ? 0 : -1}
              onChange={e => handleHeroQueryChange(e.target.value)}
            />

            <button
              type="button"
              className={`guide-picker-item is-auto${!status?.manualChampion ? ' is-selected' : ''}`}
              tabIndex={pickerOpen ? 0 : -1}
              onClick={() => handlePickHero(null)}
            >
              {detectedHero?.iconUrl && (
                <img className="guide-picker-icon" src={detectedHero.iconUrl} alt="" />
              )}
              <span>
                {detectedHero
                  ? `自動跟隨對局英雄-${detectedHero.zhTwName}`
                  : status?.detectedChampion
                    ? `自動跟隨對局英雄-${status.detectedChampion}`
                    : '自動跟隨對局英雄'}
              </span>
              {!status?.manualChampion && <span className="guide-picker-auto-tag">跟隨中</span>}
            </button>

            <div className="guide-picker-tabs" role="tablist" aria-label="英雄分類">
              <button
                type="button"
                role="tab"
                aria-selected={pickerTab === 'all'}
                tabIndex={pickerOpen ? 0 : -1}
                className={`guide-picker-tab${pickerTab === 'all' ? ' is-active' : ''}`}
                onClick={() => setPickerTab('all')}
              >
                全部英雄 ({pickerHeroes.all.length})
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={pickerTab === 'ally'}
                tabIndex={pickerOpen ? 0 : -1}
                className={`guide-picker-tab is-ally${pickerTab === 'ally' ? ' is-active' : ''}`}
                onClick={() => setPickerTab('ally')}
              >
                我方{pickerHeroes.totalAllies > 0 ? ` (${pickerHeroes.allies.length})` : ''}
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={pickerTab === 'enemy'}
                tabIndex={pickerOpen ? 0 : -1}
                className={`guide-picker-tab is-enemy${pickerTab === 'enemy' ? ' is-active' : ''}`}
                onClick={() => setPickerTab('enemy')}
              >
                敵方{pickerHeroes.totalEnemies > 0 ? ` (${pickerHeroes.enemies.length})` : ''}
              </button>
            </div>

            <div className="guide-picker-list">
              {activePickerList.length > 0 ? (
                activePickerList.map(h => {
                  const isMe =
                    status?.detectedChampion && matchHeroKey(h, status.detectedChampion);
                  const isCurrent = guide?.hero.slug === h.slug;
                  return (
                    <button
                      type="button"
                      key={`${pickerTab}-${h.slug}`}
                      tabIndex={pickerOpen ? 0 : -1}
                      className={`guide-picker-item${isCurrent ? ' is-selected' : ''}`}
                      onClick={() => handlePickHero(h)}
                    >
                      {h.iconUrl && <img className="guide-picker-icon" src={h.iconUrl} alt="" />}
                      <span>{h.zhTwName}</span>
                      {isMe && <span className="guide-picker-role-tag is-me">我</span>}
                      <span className="guide-picker-sub">
                        {h.tier} · {h.winRate.toFixed(1)}%
                      </span>
                    </button>
                  );
                })
              ) : (
                <div className="guide-picker-empty">
                  {heroQuery.trim()
                    ? '無符合搜尋條件的英雄'
                    : pickerTab === 'ally'
                      ? '進入對局後自動顯示我方英雄'
                      : pickerTab === 'enemy'
                        ? '進入對局後自動顯示敵方英雄'
                        : '尚無英雄資料'}
                </div>
              )}
            </div>
          </div>
        </div>
      </div>

      {isHeroLoading ? (
        <div className="guide-loading-view" role="status" aria-live="polite">
          <div className="guide-loading-hero">
            <div className="guide-loading-spinner-wrap">
              <div className="guide-loading-ring" />
              {pendingHero?.iconUrl ? (
                <img
                  className="guide-loading-avatar"
                  src={pendingHero.iconUrl}
                  alt={pendingHero.name}
                />
              ) : (
                <span className="guide-loading-dot" />
              )}
            </div>
            <div className="guide-loading-text">
              {pendingHero?.name ? `正在載入 ${pendingHero.name} 攻略…` : '載入繁體攻略中…'}
            </div>
          </div>
          <div className="guide-skeleton-stack" aria-hidden="true">
            <div className="guide-skeleton-block is-hero-card" />
            <div className="guide-skeleton-row">
              <div className="guide-skeleton-block is-tab" />
              <div className="guide-skeleton-block is-tab" />
              <div className="guide-skeleton-block is-tab" />
            </div>
            <div className="guide-skeleton-block is-items" />
            <div className="guide-skeleton-block is-aug" />
            <div className="guide-skeleton-block is-aug" />
            <div className="guide-skeleton-block is-aug" />
          </div>
        </div>
      ) : error && !guide ? (
        <div className="guide-empty is-err">{error}</div>
      ) : guide ? (
        <div className="guide-scroll" key={guide.hero.slug}>
          {error && <div className="guide-inline-error">{error}</div>}
          {/* Hero Header Card */}
          <div className="guide-hero-card">
            <div className="guide-hero-left">
              {guide.hero.iconUrl && (
                <img className="guide-hero-portrait" src={guide.hero.iconUrl} alt="" />
              )}
              <div>
                <div className="guide-hero-name-sm">{guide.hero.zhTwName}</div>
                <div className="guide-hero-title-lg">
                  {guide.heroTitle || guide.hero.riotId}
                </div>
              </div>
            </div>

            <div className="guide-hero-right">
              {guide.summonerSpells.length > 0 && (
                <div className="guide-meta-group">
                  <div className="guide-meta-label">召喚師技能</div>
                  <div className="guide-spell-row">
                    {guide.summonerSpells.slice(0, 2).map(sp => (
                      <div className="guide-spell-item" key={sp.id}>
                        {sp.iconUrl && <img src={sp.iconUrl} alt={sp.zhTwName} />}
                        <span>{sp.zhTwName}</span>
                      </div>
                    ))}
                  </div>
                </div>
              )}
              {skillSlots.length > 0 && (
                <div className="guide-meta-group">
                  <div className="guide-meta-label">技能加點</div>
                  <div className="guide-skill-icons">
                    {skillSlots.slice(0, 3).map(slot => {
                      const sk = guide.skills[slot];
                      const cap = activeSkillCaps[slot];
                      return (
                        <div className="guide-skill-slot" key={slot} title={sk?.zhTwName || slot}>
                          <div className="guide-skill-icon-box">
                            {sk?.iconUrl ? (
                              <img src={sk.iconUrl} alt={slot} />
                            ) : (
                              <span className="guide-skill-fallback">{slot}</span>
                            )}
                            <span className="guide-skill-key-badge">{slot}</span>
                          </div>
                          {cap ? <span className="guide-skill-cap">{cap}級</span> : null}
                        </div>
                      );
                    })}
                  </div>
                </div>
              )}
            </div>
          </div>

          {/* Build / Special Play Switcher Tabs */}
          <div className="guide-build-tabs">
            {guide.builds.map(b => {
              const selected = activeTab === b.key;
              return (
                <button
                  type="button"
                  key={b.key}
                  className={`guide-build-tab${selected ? ' is-active' : ''}`}
                  onClick={() => handleSelectBuild(b.key)}
                >
                  <div className="guide-build-tab-name">{b.name}</div>
                  <div className="guide-build-tab-wr">
                    勝率 <strong>{fmtPct(b.winRate)}</strong>
                  </div>
                  {b.sampleCount > 0 && (
                    <div className="guide-build-tab-wr">
                      場次 <strong>{fmtSamples(b.sampleCount)}</strong>
                    </div>
                  )}
                </button>
              );
            })}
            {guide.specialPlays.length > 0 && (
              <button
                type="button"
                className={`guide-build-tab is-special${activeTab === '__special__' ? ' is-active' : ''}`}
                onClick={() => handleSelectBuild('__special__')}
              >
                <div className="guide-build-tab-name">特殊玩法</div>
                <div className="guide-build-tab-sub">
                  {guide.specialPlaySubtitle || `共 ${guide.specialPlays.length} 套專屬玩法`}
                </div>
              </button>
            )}
          </div>

          {/* Hero Mechanism Tips: Each tip on its own dedicated row with element icons */}
          {guide.heroTips.length > 0 && (
            <div className="guide-tips-box">
              {displayedTips.map((tip, idx) => (
                <div className="guide-tip-row" key={idx}>
                  {tip.elements.length > 0 && (
                    <div className="guide-tip-icons">
                      {tip.elements.map((el, eIdx) => (
                        <div
                          className={`guide-tip-el-icon kind-${el.kind}`}
                          key={`${el.name}-${eIdx}`}
                          title={el.name}
                        >
                          {el.iconUrl && <img src={el.iconUrl} alt={el.name} />}
                          {el.badge && <span className="guide-tip-el-badge">{el.badge}</span>}
                        </div>
                      ))}
                    </div>
                  )}
                  <div className="guide-tip-row-text">{tip.text}</div>
                  {idx === 0 && guide.heroTips.length > 1 && (
                    <button
                      type="button"
                      className="guide-tip-toggle-btn"
                      onClick={() => setTipsExpanded(v => !v)}
                      title={tipsExpanded ? '收合提示' : `展開全部 ${guide.heroTips.length} 條提示`}
                    >
                      {tipsExpanded ? '▲' : '▼'}
                    </button>
                  )}
                </div>
              ))}
            </div>
          )}

          {activeTab === '__special__' && activeSpecialPlay ? (
            <div className="guide-special-view">
              <div className="guide-special-tabs">
                {guide.specialPlays.map(sp => (
                  <button
                    type="button"
                    key={sp.id}
                    className={`guide-special-tab${sp.id === activeSpecialPlay.id ? ' is-active' : ''}`}
                    onClick={() => setActiveSpecialId(sp.id)}
                  >
                    {sp.name}
                  </button>
                ))}
              </div>

              {activeSpecialPlay.archmageLoop && (
                <div className="guide-archmage-box">
                  <div className="guide-archmage-row">
                    <span className="guide-archmage-label">互刷</span>
                    <div className="guide-archmage-val is-skills">
                      <span className="guide-am-slot">{activeSpecialPlay.archmageLoop.firstSlot}</span>
                      <span>{activeSpecialPlay.archmageLoop.firstName}</span>
                      <span className="guide-am-arrow">⇄</span>
                      <span className="guide-am-slot">{activeSpecialPlay.archmageLoop.secondSlot}</span>
                      <span>{activeSpecialPlay.archmageLoop.secondName}</span>
                    </div>
                  </div>
                  <div className="guide-archmage-row">
                    <span className="guide-archmage-label">技能急速</span>
                    <div className="guide-archmage-val">
                      <strong className="guide-am-haste">
                        {activeSpecialPlay.archmageLoop.hasteNeeded}
                      </strong>
                      <span className="guide-am-sub">
                        帶純粹主義者 - 術師{' '}
                        <strong>{activeSpecialPlay.archmageLoop.hasteWithPureMage}</strong>
                      </span>
                    </div>
                  </div>
                  <div className="guide-archmage-row">
                    <span className="guide-archmage-label">加點</span>
                    <div className="guide-archmage-val">
                      <strong>{activeSpecialPlay.archmageLoop.levelNote}</strong>
                    </div>
                  </div>
                </div>
              )}

              {activeSpecialPlay.summary && (
                <div className="guide-special-summary">{activeSpecialPlay.summary}</div>
              )}

              <section className="guide-section">
                <div className="guide-section-title">海克斯選擇</div>

                {activeSpecialPlay.requiredAugments.length > 0 && (
                  <>
                    <div className="guide-sub-head">
                      <span>必選海克斯</span>
                      <span>{activeSpecialPlay.requiredAugments.length} 個</span>
                    </div>
                    <div className="guide-aug-list">
                      {activeSpecialPlay.requiredAugments.map((a, i) => (
                        <div
                          key={`req-${a.id}-${i}`}
                          className={`guide-aug-row rarity-${a.rarity || 'prismatic'}`}
                        >
                          <div className="guide-aug-main">
                            {a.iconUrl && (
                              <span
                                className={`guide-aug-icon-frame rarity-${a.rarity || 'prismatic'}`}
                              >
                                <img className="guide-aug-icon" src={a.iconUrl} alt="" />
                              </span>
                            )}
                            <div className="guide-aug-namewrap">
                              <span className="guide-aug-name">{a.zhTwName}</span>
                              <span className={`guide-aug-rarity rarity-text-${a.rarity}`}>
                                {rarityLabel(a.rarity)}
                              </span>
                            </div>
                            <span className="guide-sp-tag is-req">必選</span>
                          </div>
                        </div>
                      ))}
                    </div>
                  </>
                )}

                {activeSpecialPlay.priorityAugments.length > 0 && (
                  <>
                    <div className="guide-sub-head">
                      <span>優先選海克斯</span>
                      <span>數量不限</span>
                    </div>
                    <div className="guide-aug-list">
                      {activeSpecialPlay.priorityAugments.map((a, i) => (
                        <div
                          key={`prio-${a.id}-${i}`}
                          className={`guide-aug-row rarity-${a.rarity || 'gold'}`}
                        >
                          <div className="guide-aug-main">
                            {a.iconUrl && (
                              <span
                                className={`guide-aug-icon-frame rarity-${a.rarity || 'gold'}`}
                              >
                                <img className="guide-aug-icon" src={a.iconUrl} alt="" />
                              </span>
                            )}
                            <div className="guide-aug-namewrap">
                              <span className="guide-aug-name">{a.zhTwName}</span>
                              <span className={`guide-aug-rarity rarity-text-${a.rarity}`}>
                                {rarityLabel(a.rarity)}
                              </span>
                            </div>
                            <span className="guide-sp-tag is-prio">優先選</span>
                          </div>
                        </div>
                      ))}
                    </div>
                  </>
                )}
              </section>

              {activeSpecialPlay.recommendedItems.length > 0 && (
                <section className="guide-section">
                  <div className="guide-section-title">推薦出裝</div>
                  <div className="guide-items-grid">
                    {activeSpecialPlay.recommendedItems.slice(0, 6).map((item, idx) => (
                      <div className="guide-item-tile" key={`${item.id}-${idx}`}>
                        {item.iconUrl && <img src={item.iconUrl} alt={item.zhTwName} />}
                        <span>{item.zhTwName}</span>
                      </div>
                    ))}
                  </div>
                </section>
              )}
            </div>
          ) : (
            <>
              {currentBuild && (
                <section className="guide-section">
                  <div className="guide-section-title">推薦出裝</div>
                  {currentBuild.starterItems.length > 0 && (
                    <>
                      <div className="guide-sub-label">出門裝</div>
                      <div className="guide-items-grid starter">
                        {currentBuild.starterItems.map(item => (
                          <div className="guide-item-tile" key={item.id}>
                            {item.iconUrl && <img src={item.iconUrl} alt={item.zhTwName} />}
                            <span>{item.zhTwName}</span>
                          </div>
                        ))}
                      </div>
                    </>
                  )}

                  {(currentBuild.recommendedItems.length > 0 ||
                    currentBuild.coreItems.length > 0) && (
                    <>
                      <div className="guide-sub-label">推薦出裝</div>
                      <div className="guide-items-grid">
                        {(currentBuild.recommendedItems.length > 0
                          ? currentBuild.recommendedItems
                          : currentBuild.coreItems
                        )
                          .slice(0, 6)
                          .map((item, idx) => (
                            <div className="guide-item-tile" key={`${item.id}-${idx}`}>
                              {item.iconUrl && <img src={item.iconUrl} alt={item.zhTwName} />}
                              <span>{item.zhTwName}</span>
                            </div>
                          ))}
                      </div>
                    </>
                  )}
                </section>
              )}

              {/* Augment Ranking List with one-way descending sort on 勝率 / 選取率 */}
              <section className="guide-section">
                <div className="guide-aug-header">
                  <div className="guide-section-title">海克斯推薦</div>
                  <div className="guide-filter-pills">
                    {(
                      [
                        ['all', '全部'],
                        ['prismatic', '稜鏡'],
                        ['gold', '金色'],
                        ['silver', '銀色'],
                      ] as const
                    ).map(([key, label]) => (
                      <button
                        type="button"
                        key={key}
                        className={`guide-filter-pill${rarityFilter === key ? ' is-active' : ''}`}
                        onClick={() => setRarityFilter(key)}
                      >
                        {label}
                      </button>
                    ))}
                  </div>
                </div>

                <div className="guide-aug-colhead">
                  <span>排名 / 海克斯</span>
                  <div className="guide-aug-colhead-right">
                    <button
                      type="button"
                      className={`guide-sort-btn${sortBy === 'winRate' ? ' is-active' : ''}`}
                      onClick={() => setSortBy('winRate')}
                      title="依勝率由高到低排序"
                    >
                      勝率{sortBy === 'winRate' ? ' ↓' : ''}
                    </button>
                    <button
                      type="button"
                      className={`guide-sort-btn${sortBy === 'pickRate' ? ' is-active' : ''}`}
                      onClick={() => setSortBy('pickRate')}
                      title="依選取率由高到低排序"
                    >
                      選取率{sortBy === 'pickRate' ? ' ↓' : ''}
                    </button>
                  </div>
                </div>

                <div className="guide-aug-list is-scrollable">
                  {visibleAugments.map((row, idx) => {
                    const displayRank = sortBy === 'winRate' ? row.rank : idx + 1;
                    return (
                      <div key={row.id} className={`guide-aug-row rarity-${row.rarity}`}>
                        <div className="guide-aug-main">
                          <span className={`guide-aug-rank rarity-text-${row.rarity}`}>
                            #{displayRank}
                          </span>
                          {row.iconUrl && (
                            <span className={`guide-aug-icon-frame rarity-${row.rarity}`}>
                              <img className="guide-aug-icon" src={row.iconUrl} alt="" />
                            </span>
                          )}
                          <div className="guide-aug-namewrap">
                            <span className="guide-aug-name">{row.zhTwName}</span>
                            <span className={`guide-aug-rarity rarity-text-${row.rarity}`}>
                              {rarityLabel(row.rarity)}
                            </span>
                          </div>
                          <div className="guide-aug-metrics">
                            <div className="guide-metric-col">
                              <strong className={sortBy === 'winRate' ? 'is-sorted' : ''}>
                                {fmtPct(row.winRate)}
                              </strong>
                              <span>勝率</span>
                            </div>
                            <div className="guide-metric-col">
                              <strong className={sortBy === 'pickRate' ? 'is-sorted' : ''}>
                                {fmtPct(row.pickRate)}
                              </strong>
                              <span>選取率</span>
                            </div>
                          </div>
                        </div>

                        {row.weaponOfDestiny && (
                          <div className="guide-wod-subrow">
                            <span className="guide-wod-label">首件推薦</span>
                            <div className="guide-wod-item">
                              {row.weaponOfDestiny.itemIconUrl && (
                                <img src={row.weaponOfDestiny.itemIconUrl} alt="" />
                              )}
                              <span>{row.weaponOfDestiny.itemZhTwName}</span>
                            </div>
                            <div className="guide-aug-metrics">
                              <div className="guide-metric-col">
                                <strong>{fmtPct(row.weaponOfDestiny.winRate)}</strong>
                                <span>勝率</span>
                              </div>
                              <div className="guide-metric-col">
                                <strong>{fmtSamples(row.weaponOfDestiny.sampleCount)}</strong>
                                <span>場次</span>
                              </div>
                            </div>
                          </div>
                        )}
                      </div>
                    );
                  })}
                </div>
              </section>

              {guide.combinations.length > 0 && (
                <section className="guide-section">
                  <div className="guide-section-title">海克斯組合</div>
                  <div className="guide-combo-grid">
                    {guide.combinations.slice(0, 6).map(combo => (
                      <div className="guide-combo-card" key={`${combo.firstId}-${combo.secondId}`}>
                        <span className="guide-combo-rank">#{combo.rank}</span>
                        <div className="guide-combo-pair">
                          <div className="guide-combo-aug">
                            {combo.firstIconUrl && (
                              <span
                                className={`guide-combo-icon-frame${combo.firstRarity ? ` rarity-${combo.firstRarity}` : ''}`}
                              >
                                <img src={combo.firstIconUrl} alt="" />
                              </span>
                            )}
                            <span>{combo.firstZhTwName}</span>
                          </div>
                          <span className="guide-combo-plus">+</span>
                          <div className="guide-combo-aug">
                            {combo.secondIconUrl && (
                              <span
                                className={`guide-combo-icon-frame${combo.secondRarity ? ` rarity-${combo.secondRarity}` : ''}`}
                              >
                                <img src={combo.secondIconUrl} alt="" />
                              </span>
                            )}
                            <span>{combo.secondZhTwName}</span>
                          </div>
                        </div>
                        <span className="guide-combo-wr">{fmtPct(combo.winRate)}</span>
                      </div>
                    ))}
                  </div>
                </section>
              )}
            </>
          )}

          <footer className="guide-footer">
            版本 {guide.dataVersion} ({guide.dataDate}) · 繁體官方 ID 自動轉換
          </footer>
        </div>
      ) : null}
    </div>
  );
}
