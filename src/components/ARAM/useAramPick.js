import {useEffect, useRef, useState} from 'react';
import {useSelector} from 'react-redux';
import ApiUtils from '../../api/api-utils';
import {desktop, perform, reportError} from '../../desktop/tauri';
import {normalizeBalance} from './balance';

function ownPickAction(session) {
  const cell = session?.localPlayerCellId;
  if (!Number.isInteger(cell) || !Array.isArray(session?.actions)) return null;
  return session.actions.flat().find(action => action?.type === 'pick' && action.actorCellId === cell) ?? null;
}

/**
 * ARAM champion select state and actions (bench swaps, subset picks, teammate preferences),
 * shared by the ARAM page and the floating window's ARAM panel.
 */
export default function useAramPick() {
  const gamePhase = useSelector(state => state.GameReducer.gamePhase);
  const champSelectIsLive = useSelector(state => state.GameReducer.champSelectIsLive);
  const champSelectSession = useSelector(state => state.GameReducer.champSelectSession);
  const sessionIdentity = useSelector(state => state.GameReducer.sessionIdentity);
  const myTeam = useSelector(state => state.GameReducer.myTeam);
  const selectedRowKeys = useSelector(state => state.GameReducer.aramPreferences);
  const [pickableChampIds, setPickableChampIds] = useState(null);
  const [swappingChampion, setSwappingChampion] = useState(null);
  const [pickingChampion, setPickingChampion] = useState(null);
  const [subsetIds, setSubsetIds] = useState(null);
  const [balance, setBalance] = useState(null);
  const swapPending = useRef(false);
  const pickPending = useRef(false);
  const mounted = useRef(true);
  const currentSession = useRef('');
  const canAct = gamePhase === 'ChampSelect' && champSelectIsLive !== false;
  const select = championIds => canAct && perform(desktop.invoke('set_aram_preferences',{championIds,...sessionIdentity}));

  const generation = sessionIdentity?.connectionGeneration;
  const sessionKey = sessionIdentity?.sessionKey;
  const benchEnabled = Boolean(champSelectSession?.benchEnabled);
  const sessionToken = JSON.stringify([generation, sessionKey]);
  currentSession.current = sessionToken;
  const benchChampions = [...new Set((Array.isArray(champSelectSession?.benchChampions) ? champSelectSession.benchChampions : [])
    .map(champion => champion?.championId).filter(id => Number.isInteger(id) && id > 0))];
  const teammates = myTeam.filter(player => player.championId !== 0);
  const timerPhase = champSelectSession?.timer?.phase;
  const subsetSession = champSelectSession?.allowSubsetChampionPicks === true;
  // In a subset pick session the bench is visible during the pick phase, but the client accepts swaps only afterwards.
  const benchOpen = !subsetSession || (timerPhase !== 'BAN_PICK' && timerPhase !== 'PLANNING');
  const subsetPhase = subsetSession && timerPhase === 'BAN_PICK';
  const ownPick = ownPickAction(champSelectSession);
  const pickOpen = subsetPhase && Boolean(ownPick) && ownPick.completed !== true;
  const currentChampion = myTeam.find(player => player.isSelf)?.championId || 0;
  const subsetKey = JSON.stringify([generation, sessionKey, subsetPhase]);
  const subsetChampions = subsetPhase && subsetIds?.key === subsetKey ? subsetIds.ids : [];
  const teamChampionIds = new Set(teammates.map(player => player.championId));
  // Your unpicked offered champions land on the bench but stay listed with your champions.
  const shownBench = benchOpen ? benchChampions : benchChampions.filter(id => !subsetChampions.includes(id));
  const busy = pickingChampion !== null || swappingChampion !== null;
  const pickableKey = JSON.stringify([
    generation, sessionKey, gamePhase, benchEnabled,
    [...new Set([...myTeam, ...(Array.isArray(champSelectSession?.benchChampions) ? champSelectSession.benchChampions : [])]
      .map(player => player?.championId).filter(id => id > 0))].sort((a, b) => a - b)
  ]);
  const pickableKnown = pickableChampIds?.key === pickableKey;

  useEffect(() => {
    mounted.current = true;
    return () => {mounted.current = false;};
  }, []);

  // During the pick phase the client already allows swapping back to your own offered champions.
  const canSwap = championId => canAct && benchEnabled && (benchOpen || subsetChampions.includes(championId)) &&
    benchChampions.includes(championId) && pickableKnown && pickableChampIds.ids.includes(championId);

  // A teammate's champion can be queued once the client says it can be swapped to.
  const canQueueTeammate = player => canAct && benchEnabled && !player.isSelf &&
    !(benchOpen && (!pickableKnown || !pickableChampIds.ids.includes(player.championId)));

  // Before the bench opens, a bench champion is queued with the teammate preferences;
  // the first preference still on the bench is swapped as soon as swaps open.
  const togglePreselect = championId => {
    if (!canAct || !benchEnabled) return;
    select(selectedRowKeys.includes(championId)
      ? selectedRowKeys.filter(id => id !== championId)
      : [...selectedRowKeys, championId]);
  };

  // The table only knows teammates' champions; keep queued bench champions and the existing order.
  const selectTeam = keys => {
    const chosen = new Set(keys);
    const kept = selectedRowKeys.filter(id => !teamChampionIds.has(id) || chosen.has(id));
    select([...kept, ...keys.filter(id => !kept.includes(id))]);
  };

  const swapChampion = async championId => {
    if (swapPending.current || !canSwap(championId)) return;
    swapPending.current = true;
    setSwappingChampion(championId);
    const expectedSession = sessionToken;
    try {
      await desktop.invoke('swap_bench_champion', {championId, ...sessionIdentity});
    } catch (error) {
      if (mounted.current && currentSession.current === expectedSession) reportError(error);
    } finally {
      swapPending.current = false;
      if (mounted.current) setSwappingChampion(null);
    }
  };

  const pickChampion = async championId => {
    if (pickPending.current || !canAct || !pickOpen || !subsetChampions.includes(championId)) return;
    pickPending.current = true;
    setPickingChampion(championId);
    const expectedSession = sessionToken;
    try {
      await desktop.invoke('pick_subset_champion', {championId, ...sessionIdentity});
    } catch (error) {
      if (mounted.current && currentSession.current === expectedSession) reportError(error);
    } finally {
      pickPending.current = false;
      if (mounted.current) setPickingChampion(null);
    }
  };

  useEffect(() => {
    let active = true;
    // Coalesce bursts of champion swaps/rerolls without reacting to unrelated session fields.
    if (!canAct || !benchEnabled) return;
    let timer;
    const fetchPickable = (attempt = 0) => {
      ApiUtils.getPickableChampionIds().then(response => {
        if (active) setPickableChampIds({key: pickableKey, ids: response.data});
      }).catch(error => {
        if (!active) return;
        if (attempt < 2) timer = setTimeout(() => fetchPickable(attempt + 1), 2000 * (attempt + 1));
        else reportError(error);
      });
    };
    timer = setTimeout(fetchPickable, 150);
    return () => {active = false; clearTimeout(timer);};
  }, [canAct, benchEnabled, pickableKey]);

  useEffect(() => {
    let active = true;
    if (!canAct || !subsetPhase) return;
    let timer;
    const fetchSubset = (attempt = 0) => {
      ApiUtils.getSubsetChampionIds().then(response => {
        const ids = Array.isArray(response.data) ? response.data.filter(id => Number.isInteger(id) && id > 0) : [];
        if (active) setSubsetIds({key: subsetKey, ids: [...new Set(ids)]});
      }).catch(error => {
        if (!active) return;
        if (attempt < 2) timer = setTimeout(() => fetchSubset(attempt + 1), 1000 * (attempt + 1));
        else reportError(error);
      });
    };
    fetchSubset();
    return () => {active = false; clearTimeout(timer);};
  }, [canAct, subsetPhase, subsetKey]);

  useEffect(() => {
    if (!subsetPhase || balance) return;
    let active = true;
    ApiUtils.getChampionsBalanceByCache().then(data => {
      const rows = normalizeBalance(data).total_aram_balance;
      if (active) setBalance(new Map(rows.map(row => [row.champion_id, row])));
    }).catch(() => {});
    return () => {active = false;};
  }, [subsetPhase, balance]);

  return {
    canAct, benchEnabled, benchOpen, pickOpen, busy, currentChampion,
    subsetChampions, shownBench, teammates, selectedRowKeys, balance,
    swappingChampion, pickingChampion,
    canSwap, canQueueTeammate, togglePreselect, selectTeam, select, swapChampion, pickChampion,
  };
}
