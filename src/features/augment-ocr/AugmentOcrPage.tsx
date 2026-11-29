import React, {useEffect, useMemo, useState} from 'react';
import {useNavigate} from 'react-router-dom';
import {augmentApi} from './api';
import {AugmentCardView} from './AugmentCardStrip';
import {HelpBadge} from './HelpBadge';
import {setDevModeEnabled} from '../../desktop/devMode';
import type {
  AugmentRecommendationSnapshot,
  AugmentServiceStatus,
  HeroIndexSummary,
  ModelDownloadProgress,
} from './types';
import './augment-ocr.css';

export default function AugmentOcrPage() {
  const navigate = useNavigate();
  const [status, setStatus] = useState<AugmentServiceStatus | null>(null);
  const [snapshot, setSnapshot] = useState<AugmentRecommendationSnapshot | null>(null);
  const [heroes, setHeroes] = useState<HeroIndexSummary[]>([]);
  const [testHeroFilter, setTestHeroFilter] = useState('');
  const [testChampion, setTestChampion] = useState('jinx');
  const [customPath, setCustomPath] = useState('');
  const [downloadProgress, setDownloadProgress] = useState<ModelDownloadProgress | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let disposed = false;
    let unlistenSnap = () => {};
    let unlistenStatus = () => {};
    let unlistenDl = () => {};

    Promise.all([augmentApi.getStatus(), augmentApi.getSnapshot()])
      .then(([st, snap]) => {
        if (disposed) return;
        setStatus(st);
        if (snap) setSnapshot(snap);
      })
      .catch(err => {
        if (!disposed) setError(err?.message ?? String(err));
      });

    augmentApi
      .listHeroes()
      .then(list => {
        if (!disposed) setHeroes(list);
      })
      .catch(() => {});

    augmentApi
      .listenSnapshot(next => {
        if (!disposed) setSnapshot(next);
      })
      .then(stop => (disposed ? stop() : (unlistenSnap = stop)))
      .catch(() => {});

    augmentApi
      .listenStatus(next => {
        if (!disposed) setStatus(next);
      })
      .then(stop => (disposed ? stop() : (unlistenStatus = stop)))
      .catch(() => {});

    augmentApi
      .listenModelProgress(prog => {
        if (!disposed) setDownloadProgress(prog);
      })
      .then(stop => (disposed ? stop() : (unlistenDl = stop)))
      .catch(() => {});

    return () => {
      disposed = true;
      unlistenSnap();
      unlistenStatus();
      unlistenDl();
    };
  }, []);

  const filteredTestHeroes = useMemo(() => {
    const q = testHeroFilter.trim().toLowerCase();
    if (!q) return heroes;
    return heroes.filter(
      h =>
        h.zhTwName.toLowerCase().includes(q) ||
        h.cnName.toLowerCase().includes(q) ||
        h.slug.toLowerCase().includes(q) ||
        h.riotId.toLowerCase().includes(q),
    );
  }, [heroes, testHeroFilter]);

  const detectedHero = useMemo(() => {
    const key = status?.detectedChampion?.trim().toLowerCase();
    if (!key) return null;
    return (
      heroes.find(
        h =>
          String(h.id) === key ||
          h.slug.toLowerCase() === key ||
          h.riotId.toLowerCase() === key ||
          h.zhTwName.toLowerCase() === key ||
          h.cnName.toLowerCase() === key,
      ) ?? null
    );
  }, [heroes, status?.detectedChampion]);

  const resolveTestChampion = () =>
    testChampion || status?.manualChampion || status?.detectedChampion || 'jinx';

  const runAction = async (fn: () => Promise<void>) => {
    setBusy(true);
    setError(null);
    try {
      await fn();
    } catch (err: unknown) {
      const msg = (err as {message?: string})?.message ?? String(err);
      setError(msg);
    } finally {
      setBusy(false);
    }
  };

  const toggleEnabled = () =>
    runAction(async () => {
      const next = await augmentApi.setEnabled(!(status?.enabled ?? false));
      setStatus(next);
      setDownloadProgress(null);
    });

  const handleDownloadModel = () =>
    runAction(async () => {
      const next = await augmentApi.downloadModel();
      setStatus(next);
      setDownloadProgress(null);
    });

  const handleToggleClickThrough = () =>
    runAction(async () => {
      const next = await augmentApi.setClickThrough(!(status?.clickThrough ?? true));
      setStatus(next);
    });

  const handleToggleGuide = (visible: boolean, collapsed: boolean) =>
    runAction(async () => {
      const next = await augmentApi.setGuideWindow(visible, collapsed);
      setStatus(next);
    });

  const handleToggleExcludeCapture = () =>
    runAction(async () => {
      const next = await augmentApi.setExcludeFromCapture(!(status?.excludeFromCapture ?? false));
      setStatus(next);
    });

  const handlePickAndRecognizeImage = () =>
    runAction(async () => {
      const picked = await augmentApi.pickImageFile();
      if (!picked) return;
      setCustomPath(picked);
      const champ = resolveTestChampion();
      const snap = await augmentApi.recognizeImage(picked, champ, true);
      setSnapshot(snap);
      setStatus(await augmentApi.getStatus());
    });

  const handleRerunCustomImage = (showOverlay: boolean, overrideChampion?: string) =>
    runAction(async () => {
      if (!customPath.trim()) {
        setError('請先點選「辨識指定圖片」選擇截圖檔案');
        return;
      }
      const champ = overrideChampion || resolveTestChampion();
      const snap = await augmentApi.recognizeImage(customPath.trim(), champ, showOverlay);
      setSnapshot(snap);
      setStatus(await augmentApi.getStatus());
    });

  const handleHideDevMode = () => {
    setDevModeEnabled(false);
    navigate('/main', {replace: true});
  };

  return (
    <div className="aug-page">
      <section className="aug-section-card">
        <div className="aug-header-row">
          <div>
            <h2 style={{margin: 0, fontSize: 18}}>開發人員選項</h2>
            <p style={{margin: '4px 0 0', fontSize: 12, opacity: 0.75}}>
              使用 PP-OCRv5 Mobile ONNX 辨識模型。此頁面提供引擎診斷、圖片辨識測試與全螢幕模擬懸浮。
            </p>
          </div>
          <div className="aug-controls-grid">
            {!status?.modelReady && (
              <button type="button" className="aug-btn" disabled={busy} onClick={handleDownloadModel}>
                下載繁體 ONNX 模型
              </button>
            )}
            <button type="button" className="aug-btn" onClick={handleHideDevMode}>
              隱藏開發人員選項
            </button>
          </div>
        </div>

        <div className="aug-status-pills">
          <span className={`aug-pill ${status?.modelReady ? 'ok' : 'warn'}`} title={status?.modelPath}>
            ONNX 模型：{status?.modelReady ? '已就緒 (PP-OCRv5)' : '尚未下載'}
          </span>
          <span className={`aug-pill ${status?.liveInGame || status?.inChampSelect ? 'ok' : ''}`}>
            對局狀態：
            {status?.liveInGame
              ? '遊戲對局中'
              : status?.inChampSelect
                ? '選角中'
                : '等待進入對局'}
          </span>
          <span className="aug-pill">
            自動偵測英雄：{detectedHero?.zhTwName || status?.detectedChampion || '無'}
          </span>
          <span className="aug-pill">
            官方繁簡字典：{status?.dictionaryCount ? `${status.dictionaryCount} 筆` : '首次啟用自動載入'}
          </span>
          <span className={`aug-pill ${status?.overlayVisible ? 'ok' : ''}`}>
            卡片懸浮層：{status?.overlayVisible ? '顯示中' : '隱藏'}
          </span>
          <span className={`aug-pill ${status?.guideVisible ? 'ok' : ''}`}>
            左側流派攻略窗：
            {status?.guideVisible
              ? status.guideCollapsed
                ? '已縮小貼邊'
                : '展開中'
              : '未開啟'}
          </span>
        </div>

        {downloadProgress && (
          <div style={{fontSize: 12, opacity: 0.85}}>
            正在下載 {downloadProgress.file}：
            {(downloadProgress.downloaded / 1024 / 1024).toFixed(1)} MB
            {downloadProgress.total > 0
              ? ` / ${(downloadProgress.total / 1024 / 1024).toFixed(1)} MB`
              : ''}
          </div>
        )}

        {(error || status?.lastError) && (
          <div style={{fontSize: 12, color: 'var(--danger, #f87171)'}}>
            {error || status?.lastError}
          </div>
        )}
      </section>

      <section className="aug-section-card">
        <div className="aug-controls-grid aug-primary-row">
          <button
            type="button"
            className={`aug-btn ${status?.enabled ? 'active' : 'primary'}`}
            disabled={busy}
            onClick={toggleEnabled}
          >
            {status?.enabled ? '● 即時監控中（點擊停止）' : '啟動即時辨識'}
          </button>

          <span className="aug-toggle-group">
            <button
              type="button"
              className="aug-btn"
              disabled={busy}
              onClick={handleToggleClickThrough}
            >
              懸浮窗滑鼠穿透：{status?.clickThrough ? '開啟' : '關閉'}
            </button>
            <HelpBadge
              label="懸浮窗滑鼠穿透說明"
              title="懸浮窗滑鼠穿透"
              lines={[
                '僅作用於選海克斯時卡片上方的推薦浮層（左側攻略視窗永遠可點擊拖動）。',
                '• 開啟（建議）：滑鼠點擊直接穿透回遊戲，不會擋到選卡或操作。',
                '• 關閉：卡片浮層可攔截滑鼠點擊，僅供測試調整時使用。',
              ]}
            />
          </span>

          <span className="aug-toggle-group">
            <button
              type="button"
              className="aug-btn"
              disabled={busy}
              onClick={handleToggleExcludeCapture}
            >
              系統截圖可見：{status?.excludeFromCapture ? '隱藏（防自拍）' : '開啟（可截圖）'}
            </button>
            <HelpBadge
              label="系統截圖可見說明"
              title="系統截圖可見"
              align="right"
              lines={[
                '控制系統截圖、OBS 錄影與 Discord 分享畫面是否能拍到懸浮窗。',
                '• 開啟（可截圖）：截圖與錄影都會包含懸浮窗，方便分享或回報問題。',
                '• 隱藏（防自拍）：只有自己螢幕看得到，直播／截圖看不到，也可避免左側視窗蓋到中央卡片時干擾 OCR。',
              ]}
            />
          </span>

          {status?.overlayVisible && (
            <button
              type="button"
              className="aug-btn"
              onClick={() => runAction(() => augmentApi.hideOverlay())}
            >
              隱藏懸浮窗
            </button>
          )}
        </div>

        <div className="aug-controls-grid">
          <button
            type="button"
            className={`aug-btn ${status?.guideVisible ? 'active' : 'primary'}`}
            disabled={busy}
            onClick={() => handleToggleGuide(!(status?.guideVisible ?? false), false)}
          >
            {status?.guideVisible ? '關閉左側懸浮攻略窗' : '開啟左側懸浮攻略窗'}
          </button>
        </div>
      </section>

      <section className="aug-section-card">
        <div className="aug-header-row">
          <strong style={{fontSize: 14}}>圖片辨識與全螢幕懸浮測試</strong>
          <span style={{fontSize: 12, color: 'var(--muted)'}}>
            離線驗證截圖座標、OCR 辨識與繁簡官方 ID 映射
          </span>
        </div>

        <div className="aug-controls-grid">
          <label style={{fontSize: 13}}>測試指定英雄：</label>
          <input
            className="aug-input"
            style={{width: 140}}
            placeholder="篩選測試英雄"
            value={testHeroFilter}
            onChange={e => setTestHeroFilter(e.target.value)}
          />
          <select
            className="aug-select"
            value={testChampion}
            onChange={e => {
              const nextChamp = e.target.value;
              setTestChampion(nextChamp);
              if (customPath.trim()) {
                handleRerunCustomImage(false, nextChamp);
              }
            }}
          >
            {filteredTestHeroes.map(h => (
              <option key={h.slug} value={h.slug}>
                {h.zhTwName} ({h.cnName} / {h.riotId}) - {h.tier}
              </option>
            ))}
          </select>
          <button
            type="button"
            className="aug-btn primary"
            disabled={busy}
            onClick={handlePickAndRecognizeImage}
          >
            辨識指定圖片（全螢幕模擬懸浮）
          </button>
          {customPath && (
            <button
              type="button"
              className="aug-btn"
              disabled={busy}
              onClick={() => handleRerunCustomImage(true)}
            >
              重新全螢幕預覽
            </button>
          )}
        </div>

        {customPath && (
          <div
            style={{
              fontSize: 12,
              color: 'var(--muted)',
              overflow: 'hidden',
              textOverflow: 'ellipsis',
              whiteSpace: 'nowrap',
            }}
            title={customPath}
          >
            目前圖片：{customPath}
          </div>
        )}

        {snapshot && (
          <>
            <div className="aug-dev-subpanel">
              <div className="aug-header-row">
                <strong>
                  辨識結果預覽：
                  {snapshot.hero
                    ? `${snapshot.hero.zhTwName} (${snapshot.hero.cnName})`
                    : '未指定英雄'}
                </strong>
                <div className="aug-status-pills">
                  <span className="aug-pill ok">
                    ONNX OCR：{snapshot.timing.ocrMs.toFixed(1)} ms
                  </span>
                  <span className="aug-pill">
                    比對＋查表：{snapshot.timing.matchMs.toFixed(1)} ms
                  </span>
                  <span className="aug-pill">
                    總耗時：{snapshot.timing.totalMs.toFixed(1)} ms
                  </span>
                  <span className="aug-pill">
                    資料版本：{snapshot.dataVersion} ({snapshot.dataDate})
                  </span>
                </div>
              </div>

              <div className="aug-preview-grid">
                {snapshot.cards.map(card => (
                  <AugmentCardView key={card.slotIndex} card={card} />
                ))}
              </div>
            </div>

            <div className="aug-dev-subpanel">
              <strong>繁體 OCR → 官方數字 ID → 簡體數據源轉換明細</strong>
              <table className="aug-mapping-table">
                <thead>
                  <tr>
                    <th>卡位</th>
                    <th>OCR 原文</th>
                    <th>信心度</th>
                    <th>官方 ID</th>
                    <th>台服繁體名 (zh_TW)</th>
                    <th>數據源簡體名 (zh_CN)</th>
                    <th>比對方式</th>
                    <th>評級 / 勝率</th>
                  </tr>
                </thead>
                <tbody>
                  {snapshot.cards.map(card => (
                    <tr key={card.slotIndex}>
                      <td>#{card.slotIndex + 1}</td>
                      <td>{card.rawOcrText || '--'}</td>
                      <td>{(card.ocrConfidence * 100).toFixed(1)}%</td>
                      <td>{card.matched?.id ?? '--'}</td>
                      <td>
                        <strong>{card.matched?.zhTwName ?? '未命中'}</strong>
                      </td>
                      <td>{card.matched?.cnName ?? '--'}</td>
                      <td>{card.matched?.matchMethod ?? '--'}</td>
                      <td>
                        {card.tier || '--'} /{' '}
                        {card.winRate !== null ? `${(card.winRate * 100).toFixed(1)}%` : '--'}
                      </td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </div>
          </>
        )}
      </section>
    </div>
  );
}
