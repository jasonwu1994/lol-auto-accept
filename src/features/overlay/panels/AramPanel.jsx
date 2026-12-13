import React, {useMemo, useState} from 'react';
import {useSelector} from 'react-redux';
import {useTranslation} from 'react-i18next';
import useChampionData from '../../../hooks/useChampionData';
import useCurrentRoster from '../../../hooks/useCurrentRoster';
import ApiUtils from '../../../api/api-utils';
import ChampionImage from '../../../components/common/ChampionImage';
import {PlayerIdentity} from '../../../components/common/PlayerTable';
import useAramPick from '../../../components/ARAM/useAramPick';
import {BalanceNote, balanceChanges, formatBalanceValue, useAramBalance} from '../../../components/ARAM/balance';

const uniqueIds = ids => [...new Set(ids.filter(id => Number.isInteger(id) && id > 0))];
// Champion ids of a list the client sent, skipping entries that are missing or not objects.
const championIds = list => (Array.isArray(list) ? list : []).map(entry => entry?.championId);

/** Floating-window version of the ARAM page: bench swaps during champ select, balance changes. */
export default function AramPanel() {
  const {t} = useTranslation();
  const inChampSelect = useSelector(state => state.GameReducer.gamePhase === 'ChampSelect');
  // Swaps only matter during champ select; afterwards the balance changes are what is left to read.
  const [picked, setPicked] = useState(null);
  const view = picked ?? (inChampSelect ? 'pick' : 'balance');
  return <div className="overlay-panel-stack">
    <div className="ov-subtabs" role="tablist" aria-label={t('overlay.panels.aram')}>
      {['pick', 'balance'].map(key => <button key={key} type="button" role="tab" aria-selected={view === key}
        className={`ov-subtab${view === key ? ' is-active' : ''}`} onClick={() => setPicked(key)}>
        {t(key === 'pick' ? 'aram.pickTab' : 'aram.balanceTab')}
      </button>)}
    </div>
    {view === 'pick' ? <PickView/> : <BalanceView/>}
  </div>;
}

function PickView() {
  useChampionData();
  const {t} = useTranslation();
  const {
    canAct, benchEnabled, benchOpen, pickOpen, busy, currentChampion,
    subsetChampions, shownBench, teammates, selectedRowKeys, balance,
    swappingChampion, pickingChampion,
    canSwap, canQueueTeammate, togglePreselect, selectTeam, select, swapChampion, pickChampion,
  } = useAramPick();

  if (!canAct) {
    return <div className="overlay-scroll"><div className="overlay-panel-empty">{t('overlay.aram.pickOutside')}</div></div>;
  }
  const queuedTeammates = teammates.filter(player => selectedRowKeys.includes(player.championId)).map(player => player.championId);
  const toggleTeammate = championId => selectTeam(queuedTeammates.includes(championId)
    ? queuedTeammates.filter(id => id !== championId)
    : [...queuedTeammates, championId]);

  return <div className="overlay-scroll">
    {subsetChampions.length > 0 && <section className="ov-section" aria-label={t('aram.yourChampions')}>
      <div className="ov-section-head">
        <h3>{t('aram.yourChampions')}</h3>
        <span>{pickOpen ? t('aram.pickHint') : t('aram.pickDone')}</span>
      </div>
      <div className="ov-champ-grid">
        {subsetChampions.map(championId => {
          const champion = ApiUtils.getChampionNameById(championId);
          const isCurrent = championId === currentChampion;
          return <button key={championId} type="button" className="ov-champ-btn" aria-pressed={isCurrent}
            data-current={isCurrent || undefined}
            aria-label={t(pickOpen ? 'aram.pickChampion' : 'aram.swapChampion', {champion})}
            disabled={busy || (!pickOpen && (isCurrent || !canSwap(championId)))}
            data-loading={pickingChampion === championId || swappingChampion === championId || undefined}
            onClick={() => pickOpen ? pickChampion(championId) : swapChampion(championId)}>
            <ChampionImage width={40} height={40} championId={championId}/>
            <span className="ov-champ-name">{champion}</span>
            <BalanceNote row={balance?.get(championId)}/>
          </button>;
        })}
      </div>
    </section>}

    {benchEnabled && <section className="ov-section" aria-label={t('aram.benchTitle')}>
      <div className="ov-section-head">
        <h3>{t('aram.benchTitle')}</h3>
        {!benchOpen && <span>{t('aram.benchLocked')}</span>}
      </div>
      {shownBench.length === 0 ? <div className="overlay-panel-empty is-inline">{t('overlay.aram.benchEmpty')}</div> :
        <div className="ov-champ-grid">
          {shownBench.map(championId => {
            const champion = ApiUtils.getChampionNameById(championId);
            if (!benchOpen) {
              const preselected = selectedRowKeys.includes(championId);
              return <button key={championId} type="button" className="ov-champ-btn" aria-pressed={preselected}
                data-current={preselected || undefined}
                title={t(preselected ? 'aram.unpreselectChampion' : 'aram.preselectChampion', {champion})}
                onClick={() => togglePreselect(championId)}>
                <ChampionImage width={40} height={40} championId={championId}/>
                <span className="ov-champ-name">{champion}</span>
                {preselected && <span className="ov-chip is-accent">{t('aram.preselected')}</span>}
              </button>;
            }
            return <button key={championId} type="button" className="ov-champ-btn"
              title={canSwap(championId) ? t('aram.swapChampion', {champion}) : t('aram.benchUnavailable')}
              disabled={swappingChampion !== null || !canSwap(championId)}
              data-loading={swappingChampion === championId || undefined}
              onClick={() => swapChampion(championId)}>
              <ChampionImage width={40} height={40} championId={championId}/>
              <span className="ov-champ-name">{champion}</span>
            </button>;
          })}
        </div>}
    </section>}

    {/* Always takes its place, so the list below does not move when the first champion is queued. */}
    {benchEnabled && <div className="ov-clear-row">
      <button type="button" className="ov-text-btn" aria-hidden={selectedRowKeys.length === 0 || undefined}
        tabIndex={selectedRowKeys.length === 0 ? -1 : undefined} data-idle={selectedRowKeys.length === 0 || undefined}
        onClick={() => select([])}>{t('aram.clear')}</button>
    </div>}

    {benchEnabled && teammates.some(player => !player.isSelf) && <section className="ov-section" aria-label={t('overlay.aram.teammates')}>
      <div className="ov-section-head">
        <h3>{t('overlay.aram.teammates')}</h3>
      </div>
      <div className="ov-list">
        {teammates.filter(player => !player.isSelf).map(player => {
          const queued = queuedTeammates.includes(player.championId);
          return <button key={player.championId} type="button" className="ov-list-row ov-teammate" aria-pressed={queued}
            data-current={queued || undefined} disabled={!canQueueTeammate(player)}
            onClick={() => toggleTeammate(player.championId)}>
            <ChampionImage width={32} height={32} championId={player.championId}/>
            <span className="ov-player-text">
              <span className="ov-player-champ">{ApiUtils.getChampionNameById(player.championId)}</span>
              <span className="ov-player-name"><PlayerIdentity player={player}/></span>
            </span>
            {queued && <span className="ov-chip is-accent">{t('aram.preselected')}</span>}
          </button>;
        })}
      </div>
    </section>}
  </div>;
}

function BalanceView() {
  useChampionData();
  const {t} = useTranslation();
  const balance = useAramBalance();
  const inChampSelect = useSelector(state => state.GameReducer.gamePhase === 'ChampSelect');
  const champSelect = useSelector(state => state.GameReducer.champSelectSession);
  const roster = useCurrentRoster();
  const [query, setQuery] = useState('');
  // useAramBalance hands over normalized rows only.
  const rows = useMemo(() => new Map((balance?.total_aram_balance ?? []).map(row => [row.champion_id, row])), [balance]);

  const sections = inChampSelect
    ? [
      {key: 'teamOne', title: t('common.teamOne'), ids: uniqueIds(championIds(champSelect?.myTeam))},
      {key: 'bench', title: t('aram.benchTitle'), ids: uniqueIds(championIds(champSelect?.benchChampions))},
    ]
    : [
      {key: 'teamOne', title: t('common.teamOne'), ids: uniqueIds(championIds(roster.teamOne))},
      {key: 'teamTwo', title: t('common.teamTwo'), ids: uniqueIds(championIds(roster.teamTwo))},
      {key: 'unassigned', title: t('common.unknownTeam'), ids: uniqueIds(championIds(roster.unassigned))},
    ];
  const shown = sections.filter(section => section.ids.length > 0);
  const search = query.trim().toLowerCase();
  const matches = search
    ? [...rows.keys()].filter(id => ApiUtils.getChampionNameById(id).toLowerCase().includes(search)).slice(0, 20)
    : [];

  return <div className="overlay-scroll">
    {balance?.version && <div className="ov-muted">{t('overlay.aram.balanceVersion', {version: balance.version})}</div>}
    {!shown.length && !search && <div className="overlay-panel-empty is-inline">{t('overlay.aram.balanceOutside')}</div>}
    {!search && shown.map(section => <section key={section.key} className="ov-section" aria-label={section.title}>
      <div className="ov-section-head"><h3 className={`player-team-${section.key}`}>{section.title}</h3></div>
      <div className="ov-list">{section.ids.map(id => <BalanceRow key={id} championId={id} row={rows.get(id)}/>)}</div>
    </section>)}
    {search && <div className="ov-list">
      {matches.length ? matches.map(id => <BalanceRow key={id} championId={id} row={rows.get(id)}/>)
        : <div className="overlay-panel-empty is-inline">{t('overlay.aram.noMatch')}</div>}
    </div>}
    <input className="ov-search" type="search" value={query} placeholder={t('overlay.aram.search')}
      aria-label={t('overlay.aram.search')} onChange={event => setQuery(event.target.value)}/>
  </div>;
}

function BalanceRow({championId, row}) {
  const {t} = useTranslation();
  const changes = balanceChanges(row);
  return <div className="ov-list-row is-static">
    <ChampionImage width={28} height={28} championId={championId}/>
    <span className="ov-champ-name">{ApiUtils.getChampionNameById(championId)}</span>
    <span className="ov-balance-chips">
      {changes.length ? changes.map(change => <span key={change.key} className={`ov-chip ${change.good ? 'is-good' : 'is-bad'}`}>
        {t(`aram.balance.${change.key}`)} {formatBalanceValue(change.value, change.percent)}
      </span>) : <span className="ov-muted">{t('overlay.aram.noChanges')}</span>}
    </span>
  </div>;
}
