import ChampionTable from '../common/ChampionTable';
import {PlayerIdentity} from '../common/PlayerTable';
import useChampionData from '../../hooks/useChampionData';
import React from 'react';
import {connect} from "react-redux";
import withErrorBoundary from "../error/withErrorBoundary";
import ApiUtils from "../../api/api-utils";
import {Button, Space, Switch} from '../common/Controls';
import {useTranslation} from 'react-i18next';
import ChampionImage from "../common/ChampionImage";
import useAramPick from './useAramPick';
import {BalanceNote} from './balance';

function ChampionsPick(props) {
  useChampionData();
  const {t} = useTranslation();
  const {
    canAct, benchEnabled, benchOpen, pickOpen, busy, currentChampion,
    subsetChampions, shownBench, teammates, selectedRowKeys, balance,
    swappingChampion, pickingChampion,
    canSwap, canQueueTeammate, togglePreselect, selectTeam, select, swapChampion, pickChampion,
  } = useAramPick();

  const columns = [
    {
      title: '',
      dataIndex: 'championId',
      render: (text) => (
        <ChampionImage width={40} height={40} championId={text}/>
      ),
    },
    {
      title: t('aram.champion'),
      dataIndex: 'championName',
      render: (text, record) => {
        const isSelfText = record.isSelf ? "(" + t('aram.isYou') + ")" : "";
        return <span>{ApiUtils.getChampionNameById(record.championId)}{isSelfText}</span>;
      },
    },
    {
      title: t('aram.summoner'),
      dataIndex: 'summonerId',
      render: (text, record) => <PlayerIdentity player={record}/>,
    }
  ];

  return (
    <>
      {subsetChampions.length > 0 &&
        <section aria-label={t('aram.yourChampions')} className="subset-section">
          <div className="pick-section-header">
            <h3>{t('aram.yourChampions')}</h3>
            <span className="pick-section-hint">{pickOpen ? t('aram.pickHint') : t('aram.pickDone')}</span>
          </div>
          <div className="subset-grid">
            {subsetChampions.map(championId => {
              const champion = ApiUtils.getChampionNameById(championId);
              const isCurrent = championId === currentChampion;
              const status = isCurrent ? t(pickOpen ? 'aram.currentChampion' : 'aram.lockedChampion') : null;
              // Before locking, a click picks; afterwards it swaps straight to another of your champions.
              const label = t(pickOpen ? 'aram.pickChampion' : 'aram.swapChampion', {champion});
              return <Button key={championId} aria-label={label}
                aria-pressed={isCurrent} className="subset-card" data-current={isCurrent || undefined}
                disabled={!canAct || busy || (!pickOpen && (isCurrent || !canSwap(championId)))}
                loading={pickingChampion === championId || swappingChampion === championId}
                onClick={() => pickOpen ? pickChampion(championId) : swapChampion(championId)}>
                <ChampionImage width={44} height={44} championId={championId}/>
                {/* The status sits beside the name so picking never adds a line or resizes the card. */}
                <span className="subset-card-text">
                  <span className="subset-card-title">
                    <span className="subset-card-name">{champion}</span>
                    {status && <span className="subset-card-status">{status}</span>}
                  </span>
                  <BalanceNote row={balance?.get(championId)}/>
                </span>
              </Button>;
            })}
          </div>
        </section>}
      {benchEnabled && shownBench.length > 0 &&
        <section aria-label={t('aram.benchTitle')} className="bench-section">
          <div className="pick-section-header">
            <h3>{t('aram.benchTitle')}</h3>
            {!benchOpen && <span className="pick-section-hint">{t('aram.benchLocked')}</span>}
          </div>
          <Space wrap>
            {shownBench.map(championId => {
              const champion = ApiUtils.getChampionNameById(championId);
              if (!benchOpen) {
                const preselected = selectedRowKeys.includes(championId);
                const label = t(preselected ? 'aram.unpreselectChampion' : 'aram.preselectChampion', {champion});
                return <Button key={championId} aria-label={label} title={label}
                  aria-pressed={preselected} className="bench-chip" data-preselected={preselected || undefined}
                  disabled={!canAct}
                  onClick={() => togglePreselect(championId)}
                  style={{height: 'auto', padding: 8}}>
                  <Space>
                    <ChampionImage width={40} height={40} championId={championId}/>
                    <span>{champion}</span>
                    {preselected && <span className="bench-chip-tag">{t('aram.preselected')}</span>}
                  </Space>
                </Button>;
              }
              const label = t('aram.swapChampion', {champion});
              return <Button key={championId} aria-label={label} className="bench-chip"
                title={canSwap(championId) ? label : t('aram.benchUnavailable')}
                disabled={swappingChampion !== null || !canSwap(championId)}
                loading={swappingChampion === championId}
                onClick={() => swapChampion(championId)}
                style={{height: 'auto', padding: 8}}>
                <Space>
                  <ChampionImage width={40} height={40} championId={championId}/>
                  <span>{champion}</span>
                </Space>
              </Button>;
            })}
          </Space>
        </section>}
      <Button disabled={!canAct} onClick={() => {
        select([]);
      }
      }>{t('aram.clear')}</Button>
      <Space wrap>
        <label htmlFor="always-on-top-btn"
               style={{userSelect: "none", fontSize: 16, marginLeft: '10px'}}>{t('aram.alwaysOnTop')}</label>
        <Switch aria-label={t('aram.alwaysOnTop')} id="always-on-top-btn" checked={props.alwaysOnTop} onChange={(checked) => {
          props.changeAlwaysOnTop(checked);
        }}></Switch>
      </Space>
      {teammates.length > 0 && <ChampionTable label={t('aram.pickTab')}
        rowKey="championId" columns={columns} rows={teammates}
        selection={{keys:selectedRowKeys, onChange:selectTeam,
          name:record => ApiUtils.getChampionNameById(record.championId),
          // Before the bench opens, teammates' champions can be queued in advance.
          disabled:record => !canQueueTeammate(record)}}
      />}
    </>
  );
}

const mapStateToProps = (state) => {
  return {
    alwaysOnTop: state.ConfigReducer.alwaysOnTop,
  }
}
const mapDispatchToProp = {
  changeAlwaysOnTop(data) {return {type:'change-alwaysOnTop',data};},
}

export default connect(mapStateToProps, mapDispatchToProp)(withErrorBoundary(ChampionsPick))
