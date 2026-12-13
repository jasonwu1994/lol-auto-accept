import React from 'react';
import {useTranslation} from 'react-i18next';
import useRecentMatches from '../../../hooks/useRecentMatches';

/** Count of earlier games shared with this game's players, on the Recent tab (like the main nav). */
export default function RecentTabBadge() {
  const {t} = useTranslation();
  const {games, loading, error} = useRecentMatches();
  const count = !loading && !error ? games.length : 0;
  if (!count) return null;
  const label = t('layout.recentData', {count});
  return <span className="overlay-tab-badge" role="img" aria-label={label} title={label}>{count}</span>;
}
