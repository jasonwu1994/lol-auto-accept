import React, {useEffect, useState} from 'react';
import {useTranslation} from 'react-i18next';
import ApiUtils from '../../api/api-utils';
import {reportError} from '../../desktop/tauri';

/** The ARAM balance table (`{version, total_aram_balance}`), refreshed hourly. */
export function useAramBalance() {
  const [balance, setBalance] = useState({});
  useEffect(() => {
    let active = true;
    let pending = false;
    const fetchData = async () => {
      if (pending) return;
      pending = true;
      try {
        const data = await ApiUtils.getChampionsBalanceByCache();
        const next = normalizeBalance(data);
        if (active) setBalance(previous => JSON.stringify(previous) === JSON.stringify(next) ? previous : next);
      } catch (error) {
        if (active) reportError(error);
      } finally {
        pending = false;
      }
    };
    fetchData();
    const interval = setInterval(fetchData, 60 * 60 * 1000);
    return () => {active = false; clearInterval(interval);};
  }, []);
  return balance;
}

/**
 * The balance payload as the pages use it, whatever the upstream sent: a string version and the
 * rows that name a champion, every modifier a finite number (missing or malformed ones read 0).
 * A row the upstream broke is dropped instead of breaking the table.
 */
export function normalizeBalance(data) {
  const source = data && typeof data === 'object' ? data : {};
  const rows = Array.isArray(source.total_aram_balance) ? source.total_aram_balance : [];
  const seen = new Set();
  const total_aram_balance = [];
  for (const row of rows) {
    if (!row || typeof row !== 'object') continue;
    const championId = Number(row.champion_id);
    if (!Number.isInteger(championId) || championId <= 0 || seen.has(championId)) continue;
    seen.add(championId);
    const clean = {...row, champion_id: championId};
    for (const {key} of BALANCE_FIELDS) {
      const value = Number(row[key]);
      clean[key] = row[key] !== null && row[key] !== '' && Number.isFinite(value) ? value : 0;
    }
    total_aram_balance.push(clean);
  }
  const version = typeof source.version === 'string' || typeof source.version === 'number' ? String(source.version) : '';
  return {version, total_aram_balance};
}

/** ARAM balance modifiers: whether a positive value helps the champion, and whether it is a percentage. */
export const BALANCE_FIELDS = Object.freeze([
  {key: 'damage_dealt', positiveGood: true, percent: true},
  {key: 'damage_taken', positiveGood: false, percent: true},
  {key: 'healing', positiveGood: true, percent: true},
  {key: 'shield_mod', positiveGood: true, percent: true},
  {key: 'tenacity', positiveGood: true, percent: false},
  {key: 'energy_regeneration', positiveGood: true, percent: true},
  {key: 'ability_haste', positiveGood: true, percent: false},
  {key: 'attack_speed_scaling', positiveGood: true, percent: true},
]);

export function formatBalanceValue(value, percent = true) {
  const signed = value > 0 ? `+${value}` : `${value}`;
  return percent ? `${signed}%` : signed;
}

/** The modifiers that differ from the default, in display order. */
export function balanceChanges(row, fields = BALANCE_FIELDS) {
  if (!row) return [];
  return fields
    .map(field => ({...field, value: row[field.key]}))
    .filter(field => Number.isFinite(field.value) && field.value !== 0)
    .map(field => ({...field, good: (field.value > 0) === field.positiveGood}));
}

/** The damage dealt / taken summary shown next to a champion during a subset pick. */
export function BalanceNote({row}) {
  const {t} = useTranslation();
  const parts = balanceChanges(row, BALANCE_FIELDS.slice(0, 2));
  if (!parts.length) return null;
  return <span className="subset-balance">{parts.map(part =>
    <span key={part.key} className={part.good ? 'balance-good' : 'balance-bad'}>
      {t(`aram.balance.${part.key}`)} {formatBalanceValue(part.value)}
    </span>)}</span>;
}
