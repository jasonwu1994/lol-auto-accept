import React from 'react';
import {useTranslation} from 'react-i18next';
import {useSelector} from 'react-redux';
import useChampionData from '../../../hooks/useChampionData';
import useDuoGroups from '../../../hooks/useDuoGroups';
import ApiUtils from '../../../api/api-utils';
import ChampionImage from '../../../components/common/ChampionImage';
import {PlayerIdentity} from '../../../components/common/PlayerTable';
import DuoHistory from '../../../components/common/DuoHistory';
import {getMaxCount, premadeGroupLabel} from '../../../components/Team';

/** Floating-window version of the Duo page: each team as premade groups, one card per group. */
export default function DuoPanel() {
  useChampionData();
  const {t} = useTranslation();
  const {groups, evidence, incomplete, historyFailed, historyCount} = useDuoGroups();
  const champSelect = useSelector(state => state.GameReducer.gamePhase) === 'ChampSelect';
  const sections = [
    {key: 'teamOne', title: t('common.teamOne')},
    {key: 'teamTwo', title: t('common.teamTwo')},
    ...(incomplete ? [{key: 'unassigned', title: t('common.unknownTeam')}] : []),
  ].filter(section => groups[section.key].length > 0);

  if (!sections.length) {
    return <div className="overlay-scroll"><div className="overlay-panel-empty">{t(champSelect ? 'overlay.duo.emptyChampSelect' : 'overlay.duo.empty')}</div></div>;
  }

  return <div className="overlay-scroll">
    {sections.map(({key, title}) => <section key={key} className="ov-team" aria-label={title}>
      <h3 className={`ov-team-title player-team-${key}`}>
        <span className="player-team-chip" aria-hidden="true"/>
        {title}
        <span className="ov-team-max">{incomplete ? `(${t('common.premade.unknown')})` : getMaxCount(groups[key], t)}</span>
      </h3>
      {groups[key].map((group, index) => {
        const {label, premade} = premadeGroupLabel(group);
        return <div key={`${key}-${index}`} className={`ov-group${premade ? ' is-premade' : ''}`}>
          <span className="ov-group-label">{t(`common.premade.${label}`)}</span>
          <div className="ov-group-players">
            {group.map(player => <div key={player.puuid} className="ov-player">
              {player.championId > 0 ? <ChampionImage width={30} height={30} championId={player.championId}/>
                : <span className="ov-champ-placeholder" aria-hidden="true"/>}
              <div className="ov-player-text">
                <span className="ov-player-line">
                  {/* Teammates who have not picked yet carry champion 0 during champ select. */}
                  <span className="ov-player-champ">{player.championId > 0 ? ApiUtils.getChampionNameById(player.championId) : t('overlay.duo.picking')}</span>
                  {player.selectedPosition && <span className="ov-chip">{player.selectedPosition}</span>}
                </span>
                <span className="ov-player-name"><PlayerIdentity player={player}/></span>
                <DuoHistory player={player} gameCount={historyCount}
                  evidence={evidence[player.puuid] ?? (historyFailed ? {status: 'error', rows: []} : undefined)}/>
              </div>
            </div>)}
          </div>
        </div>;
      })}
    </section>)}
  </div>;
}
