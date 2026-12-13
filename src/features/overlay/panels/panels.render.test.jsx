import React from 'react';
import {it, expect, vi} from 'vitest';
import {renderToStaticMarkup} from 'react-dom/server';
import {Provider} from 'react-redux';
import {configureStore} from '@reduxjs/toolkit';
import store from '../../../redux/store';
import i18n from '../../../i18n/i18n';
import DuoPanel from './DuoPanel';
import AramPanel from './AramPanel';
import RecentPanel from './RecentPanel';
import RecentTabBadge from './RecentTabBadge';

const recent = vi.hoisted(() => ({value: {games: [], loading: false, error: null}}));
vi.mock('../../../hooks/useRecentMatches', () => ({default: () => recent.value}));
vi.mock('../../../hooks/useChampionData', () => ({default: () => {}}));
vi.mock('../../../components/common/ChampionImage', () => ({default: ({championId}) => <span>champion:{championId}</span>}));
vi.mock('../../../api/api-utils', () => ({default: {getCachedSummoner: () => undefined, getChampionNameById: id => `Champion ${id}`}}));

const render = (Panel, game) => {
  const state = {...store.getState(), AuthReducer: {connection: 'Connected'}, GameReducer: {...store.getState().GameReducer, ...game}};
  return renderToStaticMarkup(<Provider store={configureStore({reducer: () => state})}><Panel/></Provider>);
};

it('lists both teams of the current game as groups', () => {
  const html = render(DuoPanel, {gameflowSession: {gameData: {gameId: 'panel-duo',
    teamOne: [{puuid: 'one', championId: 1, teamParticipantId: 1}, {puuid: 'two', championId: 2, teamParticipantId: 1}],
    teamTwo: [{puuid: 'three', championId: 3, teamParticipantId: 2}]}}});
  expect(html).toContain(i18n.t('common.teamOne'));
  expect(html).toContain(i18n.t('common.teamTwo'));
  expect(html).toContain('ov-group is-premade');
  for (const id of [1, 2, 3]) expect(html).toContain(`champion:${id}`);
});

it('says when there is no game yet', () => {
  expect(render(DuoPanel, {gameflowSession: {}})).toContain(i18n.t('overlay.duo.empty'));
});

it('opens on the bench during champ select and on balance afterwards', () => {
  const champSelect = render(AramPanel, {gamePhase: 'ChampSelect', champSelectIsLive: true,
    champSelectSession: {benchEnabled: true, benchChampions: [{championId: 7}]}, myTeam: []});
  expect(champSelect).toContain(i18n.t('aram.benchTitle'));
  expect(champSelect).toContain('champion:7');

  const inGame = render(AramPanel, {gamePhase: 'InProgress', champSelectSession: {}, myTeam: [],
    gameflowSession: {gameData: {teamOne: [{puuid: 'one', championId: 1}], teamTwo: []}}});
  expect(inGame).toContain('aria-selected="true"');
  expect(inGame).toContain(i18n.t('overlay.aram.search'));
  expect(inGame).toContain('champion:1');
});

it('lists earlier games with the players met again and what they play now', () => {
  recent.value = {loading: false, error: null, games: [{gameId: 9, gameIndex: 0, gameCreationDate: '2026-12-01T10:00:00Z',
    teams: [{teamId: 100, win: 'Win'}],
    participants: [{teamId: 100, championId: 64, stats: {kills: 3, deaths: 1, assists: 7}, player: {puuid: 'met', gameName: 'Met', tagLine: 'TW2'}}]}]};
  const html = render(RecentPanel, {gamePhase: 'InProgress',
    gameflowSession: {gameData: {gameId: 'now', teamOne: [{puuid: 'met', championId: 5}], teamTwo: []}}});
  expect(html).toContain(i18n.t('overlay.recent.gameTitle', {n: 1}));
  expect(html).toContain('Met#TW2');
  expect(html).toContain('3/1/7');
  expect(html).toContain('champion:64');
  expect(html).toContain('champion:5');
});

it('explains the recent panel outside a game and when nobody was met', () => {
  recent.value = {games: [], loading: false, error: null};
  expect(render(RecentPanel, {gamePhase: 'Lobby'})).toContain(i18n.t('overlay.recent.empty'));
  const config = {...store.getState().ConfigReducer, recentTeammateCheckGameCount: 5};
  const state = {...store.getState(), AuthReducer: {connection: 'Connected'}, ConfigReducer: config, GameReducer: {...store.getState().GameReducer, gamePhase: 'InProgress'}};
  const html = renderToStaticMarkup(<Provider store={configureStore({reducer: () => state})}><RecentPanel/></Provider>);
  expect(html).toContain(i18n.t('overlay.recent.none', {count: 5}));
});

it('badges the Recent tab only once a lookup found games', () => {
  recent.value = {games: [{gameId: 1}, {gameId: 2}], loading: false, error: null};
  expect(render(RecentTabBadge, {})).toContain('>2</span>');
  recent.value = {games: [{gameId: 1}], loading: true, error: null};
  expect(render(RecentTabBadge, {})).toBe('');
  recent.value = {games: [], loading: false, error: null};
  expect(render(RecentTabBadge, {})).toBe('');
});

it('shows what it can of a stored game with missing pieces', () => {
  recent.value = {loading: false, error: null, games: [{gameId: 3, gameIndex: 1, gameCreationDate: 'not a date',
    teams: [null, {teamId: 200, win: 'Fail'}],
    participants: [null, {teamId: 200, championId: 7, player: null, stats: null}, {teamId: 200, championId: 8, player: {puuid: 'p', gameName: 'Named'}}]}]};
  const html = render(RecentPanel, {gamePhase: 'InProgress', gameflowSession: {}});
  expect(html).toContain('champion:7');
  expect(html).toContain('Named');
  expect(html).toContain('Lose');
  expect(html).toContain('—/—/—');
});
