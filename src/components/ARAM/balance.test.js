import {describe, expect, it} from 'vitest';
import {balanceChanges, normalizeBalance} from './balance';
import {orderBalanceRows} from '../common/balanceOrder';

describe('normalizeBalance', () => {
  it('keeps every usable row when the upstream sends broken ones', () => {
    const data = normalizeBalance({version: 16.24, total_aram_balance: [
      null, 'x', {champion_id: 'abc'}, {champion_id: 0},
      {champion_id: 222, damage_dealt: 5, damage_taken: '-5', healing: null, tenacity: 'n/a'},
      {champion_id: '57', damage_dealt: -10},
      {champion_id: 222, damage_dealt: 99},
    ]});
    expect(data.version).toBe('16.24');
    expect(data.total_aram_balance.map(row => row.champion_id)).toEqual([222, 57]);
    expect(data.total_aram_balance[0]).toMatchObject({damage_dealt: 5, damage_taken: -5, healing: 0, tenacity: 0});
    expect(balanceChanges(data.total_aram_balance[0]).map(change => change.key)).toEqual(['damage_dealt', 'damage_taken']);
  });

  it('turns anything that is not a balance payload into an empty table', () => {
    for (const bad of [null, undefined, 'error', 42, [], {total_aram_balance: {}}, {version: {}, total_aram_balance: null}]) {
      expect(normalizeBalance(bad)).toEqual({version: '', total_aram_balance: []});
    }
  });

  it('orders the cleaned rows without failing on a partial champ select', () => {
    const rows = normalizeBalance({total_aram_balance: [{champion_id: 1}, {champion_id: 2}]}).total_aram_balance;
    expect(orderBalanceRows(rows, {myTeam: [null, {cellId: 0, championId: 2}], benchChampions: null}).map(row => row.champion_id))
      .toEqual([2, 1]);
  });
});
