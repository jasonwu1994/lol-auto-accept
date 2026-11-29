import React from 'react';
import type {AugmentRecommendationSnapshot, CardRecommendation} from './types';

function formatPercent(value: number | null | undefined, alreadyPercent = false): string {
  if (value === null || value === undefined || Number.isNaN(value)) return '--';
  const pct = alreadyPercent ? value : value * 100;
  return `${pct.toFixed(1)}%`;
}

function formatSamples(count: number | null | undefined): string {
  if (!count) return '--';
  if (count >= 10000) return `${(count / 10000).toFixed(1)}萬`;
  return count.toLocaleString();
}

function winRateClass(winRate: number | null): string {
  if (winRate === null) return '';
  if (winRate >= 0.53) return 'is-high';
  if (winRate >= 0.48) return 'is-mid';
  return 'is-low';
}

type TierLetter = 'S' | 'A' | 'B' | 'C' | 'D';

function tierKey(tier: string): TierLetter | '' {
  const key = (tier || '').trim().toUpperCase().slice(0, 1);
  if (key === 'S' || key === 'A' || key === 'B' || key === 'C' || key === 'D') return key;
  return '';
}

// Pixel-exact Blitz tier fill & outline/letter colors sampled from Blitz UI screenshots.
const BLITZ_TIER_FILL: Record<TierLetter, string> = {
  S: '#F4AF25',
  A: '#32D8D2',
  B: '#9DD5D7',
  C: '#C3D3D6',
  D: '#595D66',
};

const BLITZ_DARK = '#0E1015';

/**
 * Exact Blitz-style shield badge: dark rounded outer crest (#0E1015), solid tier-colored
 * upper shield with bold dark letter, dark V-cutout, and matching bottom chevron bar.
 */
export function BlitzTierBadge({
  tier,
  size = 28,
}: {
  tier: TierLetter;
  size?: number;
}) {
  const fill = BLITZ_TIER_FILL[tier];
  const height = Math.round((size * 88) / 68);
  return (
    <svg
      className={`aug-blitz-shield aug-tier-${tier}`}
      width={size}
      height={height}
      viewBox="0 0 68 88"
      fill="none"
      role="img"
      aria-label={`Tier ${tier}`}
    >
      {/* Outer dark rounded crest border */}
      <path
        d="M17 4 H51 Q63 4 63 16 V57 Q63 63 58 66.5 L37.5 80.5 Q34 83 30.5 80.5 L10 66.5 Q5 63 5 57 V16 Q5 4 17 4 Z"
        fill={BLITZ_DARK}
      />
      {/* Upper shield body */}
      <path
        d="M18.5 10.5 H49.5 Q56.5 10.5 56.5 17.5 V47.5 L34 62.5 L11.5 47.5 V17.5 Q11.5 10.5 18.5 10.5 Z"
        fill={fill}
      />
      {/* Bottom V-chevron bar */}
      <path
        d="M11.5 54.5 L34 69.5 L56.5 54.5 V61.5 L35.8 75.3 Q34 76.5 32.2 75.3 L11.5 61.5 Z"
        fill={fill}
      />
      {/* Bold dark tier letter */}
      <text
        x="34"
        y="44.5"
        textAnchor="middle"
        fill={BLITZ_DARK}
        fontSize="31"
        fontWeight="900"
        fontFamily="Inter, 'Segoe UI', system-ui, -apple-system, sans-serif"
      >
        {tier}
      </text>
    </svg>
  );
}

export function AugmentCardView({card}: {card: CardRecommendation}) {
  const matched = card.matched;
  const title = matched ? matched.zhTwName : card.rawOcrText || '未辨識';
  const tier = tierKey(card.tier);

  return (
    <div className="aug-card-wrap">
      {card.isRemovedFromPool && (
        <div className="aug-card-float-badges">
          <span className="aug-removed-float-tag">已移出卡池</span>
        </div>
      )}

      <div
        className={`aug-card-panel${card.isRemovedFromPool ? ' is-removed' : ''}${tier ? ` tier-${tier}` : ''}`}
      >
        <div className="aug-card-topbar">
          <div className="aug-card-identity">
            {card.iconUrl && (
              <span className={`aug-card-icon-frame${card.rarity ? ` rarity-${card.rarity}` : ''}`}>
                <img className="aug-card-icon" src={card.iconUrl} alt="" />
              </span>
            )}
            <span className="aug-card-name" title={title}>
              {title}
            </span>
          </div>

          <div className="aug-card-score-cluster">
            {tier && <BlitzTierBadge tier={tier} size={26} />}
            <div className="aug-wr-block">
              <span className={`aug-wr-num ${winRateClass(card.winRate)}`}>
                {formatPercent(card.winRate)}
              </span>
              <span className="aug-wr-caption">勝率</span>
            </div>
          </div>
        </div>

        <div className="aug-card-stats-bar">
          <div className="aug-stat-cell">
            <span className="aug-stat-label">排名</span>
            <strong className="aug-stat-val">{card.rank ? `#${card.rank}` : '--'}</strong>
          </div>
          <div className="aug-stat-cell">
            <span className="aug-stat-label">選取</span>
            <strong className="aug-stat-val">{formatPercent(card.pickRate)}</strong>
          </div>
          <div className="aug-stat-cell">
            <span className="aug-stat-label">場次</span>
            <strong className="aug-stat-val">{formatSamples(card.sampleCount)}</strong>
          </div>
        </div>

        {card.buildScores.length > 0 && (
          <div className="aug-build-chips">
            {card.buildScores.slice(0, 3).map(bs => (
              <span className="aug-build-chip" key={bs.buildKey}>
                <span className="aug-build-chip-name">{bs.buildName}</span>
                <strong>{formatPercent(bs.winRate)}</strong>
              </span>
            ))}
          </div>
        )}

        {card.specialPlays.length > 0 && (
          <div className="aug-special-box">
            {card.specialPlays.slice(0, 2).map((sp, idx) => (
              <div className="aug-special-line" key={`${sp.title}-${idx}`}>
                <span
                  className={`aug-special-badge ${sp.role === 'required' ? 'is-req' : 'is-prio'}`}
                >
                  {sp.role === 'required' ? '★ 必拿' : '◆ 套路'}
                </span>
                <span className="aug-special-title">{sp.title}</span>
              </div>
            ))}
          </div>
        )}

        {card.synergies.length > 0 && (
          <div className="aug-synergy-list">
            {card.synergies.slice(0, 2).map(syn => (
              <div className="aug-synergy-row" key={syn.partnerId}>
                <span>搭 {syn.partnerZhTwName}</span>
                <strong>{formatPercent(syn.winRate)}</strong>
              </div>
            ))}
          </div>
        )}

        {card.weaponOfDestiny && (
          <div className="aug-tip-box">
            首件推薦：{card.weaponOfDestiny.itemZhTwName} ({formatPercent(card.weaponOfDestiny.winRate)})
          </div>
        )}

        {card.heroTips.length > 0 && (
          <div className="aug-tip-box" title={card.heroTips[0]}>
            {card.heroTips[0]}
          </div>
        )}
      </div>
    </div>
  );
}

export function HeroTopBar({
  snapshot,
  interactive = false,
  onClose,
  closeLabel = '隱藏',
}: {
  snapshot: AugmentRecommendationSnapshot;
  interactive?: boolean;
  onClose?: () => void;
  closeLabel?: string;
}) {
  const hero = snapshot.hero;
  const heroTier = tierKey(hero?.tier || '');
  const primaryBuild =
    snapshot.builds.find(b => b.key === snapshot.defaultBuildKey) ?? snapshot.builds[0];

  return (
    <div className={`aug-hero-bar${interactive ? ' is-interactive' : ''}`}>
      {hero?.iconUrl && <img className="aug-hero-avatar" src={hero.iconUrl} alt="" />}
      <div className="aug-hero-meta">
        <div className="aug-hero-title">
          <span>{hero ? hero.zhTwName : '未鎖定英雄'}</span>
          {heroTier && <BlitzTierBadge tier={heroTier} size={22} />}
          {hero && <span>勝率 {hero.winRate.toFixed(1)}%</span>}
        </div>
        <div className="aug-hero-sub">
          <span>版本 {snapshot.dataVersion || '--'}</span>
          {primaryBuild?.skillOrder && <span>加點 {primaryBuild.skillOrder}</span>}
          {primaryBuild?.name && <span>主推 {primaryBuild.name}</span>}
        </div>
      </div>

      <span className="aug-latency-pill">OCR {snapshot.timing.ocrMs.toFixed(1)}ms</span>

      {interactive && onClose && (
        <button type="button" className="aug-btn" onClick={onClose}>
          {closeLabel}
        </button>
      )}
    </div>
  );
}
