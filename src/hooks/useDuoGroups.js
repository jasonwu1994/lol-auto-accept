import {useEffect, useState} from 'react';
import {useSelector, useStore} from 'react-redux';
import {groupCurrentTeam} from '../components/common/premade';
import {idleEvidence, loadDuoEncounters, prepareDuoRoster} from '../components/common/duoEncounters';
import useCurrentRoster from './useCurrentRoster';
import ApiUtils from '../api/api-utils';
import {desktop} from '../desktop/tauri';

let retainedDuo = null;

/**
 * Premade groups of the current game, shared by the Duo page and the floating window's
 * Duo panel: hidden players' recent games are read to tell who queued together.
 */
export default function useDuoGroups() {
  const store = useStore();
  const baseRoster = useCurrentRoster();
  const game = useSelector(state => state.GameReducer);
  const historyEnabled = useSelector(state => state.ConfigReducer.isCheckHiddenPlayerHistory ?? true);
  const historyCount = useSelector(state => state.ConfigReducer.hiddenPlayerHistoryGameCount ?? 5);
  const {gameflowIsLive, gameflowSession, sessionIdentity, gamePhase} = game;
  const canRefresh = gameflowIsLive !== false && ['ChampSelect','GameStart','InProgress','PreEndOfGame'].includes(gamePhase);
  const gameId = gameflowSession?.gameData?.gameId;
  const rosterKey = JSON.stringify([gameId, baseRoster, historyEnabled, historyCount]);
  const requestKey = JSON.stringify([sessionIdentity, gamePhase, gameId, baseRoster, historyEnabled, historyCount]);
  const [result, setResult] = useState(() => retainedDuo);
  useEffect(() => {
    if (!canRefresh) return;
    if (!Object.values(baseRoster).some(team => team.length)) return;
    let active = true;
    let timer;
    const identity = sessionIdentity;
    const assertCurrent = () => {
      const current = desktop.session();
      if (current.connectionGeneration !== identity?.connectionGeneration || current.sessionKey !== identity?.sessionKey) throw new Error('Client session changed');
      const config = store.getState().ConfigReducer;
      if (historyEnabled && (!config.isCheckHiddenPlayerHistory || config.hiddenPlayerHistoryGameCount !== historyCount)) throw new Error('History settings changed');
    };
    const load = (attempt = 0) => {
      loadDuoEncounters(`${requestKey}:${attempt}`, baseRoster, gameId, ApiUtils, assertCurrent,
        ['GameStart','InProgress','PreEndOfGame'].includes(gamePhase), historyCount, historyEnabled)
        .then(value => {
          if (!active) return;
          retainedDuo = {key:requestKey, rosterKey, ...value};
          setResult(retainedDuo);
          if (attempt < 2 && Object.values(value.evidence).some(item => ['unknownTeam','error','partial'].includes(item.status))) {
            timer = setTimeout(() => load(attempt + 1), 2500);
          }
        })
        .catch(() => {if (active && retainedDuo?.rosterKey !== rosterKey) {retainedDuo = {key:requestKey, rosterKey, roster:prepareDuoRoster(baseRoster, [], [], historyEnabled), evidence:{}, failed:true};setResult(retainedDuo);}});
    };
    load();
    return () => {active = false; clearTimeout(timer);};
  }, [requestKey, canRefresh]);
  const current = !canRefresh || result?.rosterKey === rosterKey ? result : null;
  const roster = current?.roster ?? prepareDuoRoster(baseRoster, [], [], historyEnabled);
  // Without a live game no lookup runs, so settle every player instead of waiting forever.
  const evidence = !historyEnabled ? {} : canRefresh ? current?.evidence ?? {} : idleEvidence(roster, current?.evidence);
  const groups = Object.fromEntries(Object.entries(roster).map(([key, players]) => [key, groupCurrentTeam(players, evidence)]));
  return {groups, evidence, incomplete: groups.unassigned.length > 0, historyFailed: Boolean(current?.failed), historyCount};
}
