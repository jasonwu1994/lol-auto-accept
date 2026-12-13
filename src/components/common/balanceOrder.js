// Champions of this champ select (team by cell, then the bench) first, the rest in upstream order.
// Champ select entries may be missing or partial while the client updates; those are skipped.
export function orderBalanceRows(rows,session) {
  if(!Array.isArray(rows))return [];
  const list=value=>(Array.isArray(value)?value:[]).filter(entry=>entry&&typeof entry==='object');
  const team=list(session?.myTeam).sort((a,b)=>(Number(a.cellId)||0)-(Number(b.cellId)||0));
  const ids=[...new Set([...team,...list(session?.benchChampions)].map(player=>player.championId).filter(id=>id>0))];
  const priority=new Map(ids.map((id,index)=>[id,index]));
  return rows.filter(row=>row&&typeof row==='object').sort((a,b)=>(priority.get(a.champion_id) ?? ids.length)-(priority.get(b.champion_id) ?? ids.length));
}
