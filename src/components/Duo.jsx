import {formatPremadeGroup} from './common/premade';
import {readRetainedIdentity, resolvePlayerIdentity} from './common/playerIdentity';
import PlayerTable from './common/PlayerTable';
import React from 'react';
import Team from './Team';
import withErrorBoundary from './error/withErrorBoundary';
import {useTranslation} from 'react-i18next';
import {message} from './common/Controls';
import ApiUtils from '../api/api-utils';
import {desktop} from '../desktop/tauri';
import useDuoGroups from '../hooks/useDuoGroups';

export async function copyPremadeGroup(group, t) {
  const players = await Promise.all(group.map(async player => {
    const identity = readRetainedIdentity(player) ?? await resolvePlayerIdentity(player,
      puuid => ApiUtils.getSummonerByPuuidFromCache(puuid),
      id => ApiUtils.getSummonersById(id));
    return {...player, name: identity.name || t('common.unknown'),
      championName: player.championId > 0 ? ApiUtils.getChampionNameById(player.championId) : t('common.unknown')};
  }));
  await desktop.invoke('write_clipboard', {text: formatPremadeGroup(players, t)});
}

function Duo() {
  const {t} = useTranslation();
  const [messageApi, contextHolder] = message.useMessage();
  const {groups: duoList, evidence, incomplete, historyFailed, historyCount} = useDuoGroups();
  const copyGroup = async group => {
    try {
      await copyPremadeGroup(group, t);
      messageApi.success(t('common.copy_success'));
    } catch {
      messageApi.error(t('common.copy_failure'));
    }
  };
  return <div>
    {contextHolder}
    <PlayerTable>
      {duoList.teamOne.length > 0 && <Team title={t('common.teamOne')} team={duoList.teamOne} side="teamOne" incomplete={incomplete} onCopyGroup={copyGroup} evidence={evidence} historyFailed={historyFailed} historyCount={historyCount}/>}
      {duoList.teamTwo.length > 0 && <Team title={t('common.teamTwo')} team={duoList.teamTwo} side="teamTwo" incomplete={incomplete} onCopyGroup={copyGroup} evidence={evidence} historyFailed={historyFailed} historyCount={historyCount}/>}
      {incomplete && <Team title={t('common.unknownTeam')} team={duoList.unassigned} onCopyGroup={copyGroup} evidence={evidence} historyFailed={historyFailed} historyCount={historyCount}/>}
    </PlayerTable>
  </div>;
}

export default withErrorBoundary(Duo);
