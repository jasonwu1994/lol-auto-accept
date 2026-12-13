import React, {useMemo} from 'react';
import {useSelector} from 'react-redux';
import {useTranslation} from 'react-i18next';
import useChampionData from '../../../hooks/useChampionData';
import useRecentMatches from '../../../hooks/useRecentMatches';
import ApiUtils from '../../../api/api-utils';
import ChampionImage from '../../../components/common/ChampionImage';
import {recentTeams, recentTeamResult} from '../../../components/common/RecentUtils';
import {currentChampionsByPuuid} from '../../../components/common/currentPlayers';
import {desktop} from '../../../desktop/tauri';

const LOOKUP_PHASES = ['ChampSelect', 'GameStart', 'InProgress', 'Reconnect'];

/** Floating-window version of the Recent page: earlier games shared with players of this game. */
export default function RecentPanel() {
  useChampionData();
  const {t} = useTranslation();
  const {games, loading, error} = useRecentMatches();
  const phase = useSelector(state => state.GameReducer.gamePhase);
  const session = useSelector(state => state.GameReducer.gameflowSession);
  const count = useSelector(state => state.ConfigReducer.recentTeammateCheckGameCount);
  const connected = useSelector(state => state.AuthReducer.connection) === 'Connected';
  const currentChampions = useMemo(() => currentChampionsByPuuid(session), [session]);
  const ownerPuuid = desktop.snapshot()?.currentSummoner?.puuid;
  const inMatch = connected && LOOKUP_PHASES.includes(phase);

  if (!games.length) {
    const key = error ? 'common.unavailable' : !inMatch ? 'overlay.recent.empty'
      : loading ? 'common.loading' : phase === 'ChampSelect' ? 'overlay.recent.noneChampSelect' : 'overlay.recent.none';
    return <div className="overlay-scroll">
      <div className="overlay-panel-empty" role={loading && inMatch ? 'status' : undefined}>{t(key, {count})}</div>
    </div>;
  }

  return <div className="overlay-scroll">
    {games.map(game => <section key={game.gameId} className="ov-recent-game" aria-label={t('overlay.recent.gameTitle', {n: game.gameIndex + 1})}>
      <h3 className="ov-recent-head">
        <span>{t('overlay.recent.gameTitle', {n: game.gameIndex + 1})}</span>
        <span className="ov-muted">{formatWhen(game.gameCreationDate ?? game.gameCreation)}</span>
      </h3>
      {recentTeams(game).map(team => {
        const result = recentTeamResult(team.win);
        const side = team.teamId === 100 ? 'teamOne' : team.teamId === 200 ? 'teamTwo' : 'unknownTeam';
        return <div key={team.teamId} className="ov-recent-team">
          <div className={`ov-team-title player-team-${side}`}>
            <span className="player-team-chip" aria-hidden="true"/>
            {t(`common.${side}`)}
            {result !== '—' && <span className={`ov-chip ${result === 'Win' ? 'is-good' : 'is-bad'}`}>{result}</span>}
          </div>
          {team.participants.map((participant, index) => <RecentPlayer key={participant.player?.puuid ?? index} participant={participant}
            self={participant.player?.puuid === ownerPuuid} currentChampionId={currentChampions.get(participant.player?.puuid)}/>)}
        </div>;
      })}
    </section>)}
  </div>;
}

function RecentPlayer({participant, self, currentChampionId}) {
  const {t} = useTranslation();
  const player = participant.player ?? {};
  const stats = participant.stats ?? {};
  const {championId} = participant;
  const name = player.gameName || player.summonerName || t('common.unknown');
  const kda = `${stats.kills ?? '—'}/${stats.deaths ?? '—'}/${stats.assists ?? '—'}`;
  return <div className={`ov-recent-row${self ? ' is-self' : ''}`}>
    <ChampionImage width={30} height={30} championId={championId}/>
    <span className="ov-player-text">
      <span className="ov-player-line">
        <span className="ov-player-champ">{name}{player.tagLine ? `#${player.tagLine}` : ''}</span>
        {self && <span className="ov-chip">{t('overlay.recent.you')}</span>}
      </span>
      <span className="ov-player-name">{ApiUtils.getChampionNameById(championId)} · {kda}</span>
    </span>
    {currentChampionId && !self && <span className="ov-recent-now" title={t('common.currentChampionTitle')}>
      {t('common.currentChampion')}
      <ChampionImage width={22} height={22} championId={currentChampionId}/>
    </span>}
  </div>;
}

function formatWhen(value) {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return '';
  return date.toLocaleString(undefined, {month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit'});
}
